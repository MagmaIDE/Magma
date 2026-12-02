//! Self-contained RESP2 wire encoder/decoder and command tokenizer for the
//! native Redis provider.  Zero external SDK dependencies; runs over
//! `tokio::net::TcpStream`.

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::model::{DataValue, Obj};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RespValue {
    SimpleString(String),
    Error(String),
    Integer(i64),
    BulkString(Vec<u8>),
    Null,
    Array(Vec<RespValue>),
}

impl RespValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            RespValue::SimpleString(s) => Some(s.as_str()),
            RespValue::BulkString(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }

    pub fn into_data_value(self) -> DataValue {
        match self {
            RespValue::Null => DataValue::Null,
            RespValue::SimpleString(s) => DataValue::from_string(s),
            RespValue::Error(e) => DataValue::from_string(format!("ERR: {e}")),
            RespValue::Integer(i) => DataValue::Int(i),
            RespValue::BulkString(b) => match String::from_utf8(b) {
                Ok(s) => DataValue::from_string(s),
                Err(e) => DataValue::blob(e.into_bytes()),
            },
            RespValue::Array(items) => {
                DataValue::array(items.into_iter().map(RespValue::into_data_value))
            }
        }
    }

    /// Convert a flat Redis `HGETALL` alternating `[field, val, ...]` array
    /// into an order-preserving [`DataValue::Object`].
    pub fn into_hash_object(self) -> DataValue {
        let RespValue::Array(items) = self else {
            return self.into_data_value();
        };
        let mut pairs = Vec::with_capacity(items.len() / 2);
        let mut iter = items.into_iter();
        while let Some(k) = iter.next() {
            let key = k.as_str().unwrap_or("").to_string();
            let val = iter
                .next()
                .map(RespValue::into_data_value)
                .unwrap_or(DataValue::Null);
            pairs.push((key, val));
        }
        DataValue::object(Obj::from_pairs(pairs))
    }
}

pub(crate) fn encode_command(args: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for arg in args {
        out.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        out.extend_from_slice(arg.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

pub(crate) async fn read_resp<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
) -> Result<RespValue, String> {
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .await
        .map_err(|e| format!("redis read error: {e}"))?;
    if n == 0 {
        return Err("redis connection closed".to_string());
    }
    let body = line.trim_end_matches(['\r', '\n']);
    let Some((prefix, rest)) = body.split_at_checked(1) else {
        return Err("empty RESP frame".to_string());
    };
    match prefix {
        "+" => Ok(RespValue::SimpleString(rest.to_string())),
        "-" => Ok(RespValue::Error(rest.to_string())),
        ":" => rest
            .parse::<i64>()
            .map(RespValue::Integer)
            .map_err(|_| format!("invalid RESP integer: {rest}")),
        "$" => {
            let len: isize = rest
                .parse()
                .map_err(|_| format!("invalid RESP bulk length: {rest}"))?;
            if len < 0 {
                return Ok(RespValue::Null);
            }
            let mut buf = vec![0u8; len as usize];
            reader
                .read_exact(&mut buf)
                .await
                .map_err(|e| format!("redis bulk read error: {e}"))?;
            let mut crlf = [0u8; 2];
            reader
                .read_exact(&mut crlf)
                .await
                .map_err(|e| format!("redis CRLF read error: {e}"))?;
            Ok(RespValue::BulkString(buf))
        }
        "*" => {
            let count: isize = rest
                .parse()
                .map_err(|_| format!("invalid RESP array length: {rest}"))?;
            if count < 0 {
                return Ok(RespValue::Null);
            }
            let mut items = Vec::with_capacity(count as usize);
            for _ in 0..count {
                items.push(Box::pin(read_resp(reader)).await?);
            }
            Ok(RespValue::Array(items))
        }
        other => Err(format!("unexpected RESP prefix: {other}")),
    }
}

pub(crate) struct RedisConn {
    reader: BufReader<TcpStream>,
}

impl RedisConn {
    pub async fn connect(
        host: &str,
        port: u16,
        user: Option<&str>,
        password: Option<&str>,
        db: Option<u32>,
    ) -> Result<Self, String> {
        let stream = TcpStream::connect((host, port))
            .await
            .map_err(|e| format!("cannot connect to Redis {host}:{port}: {e}"))?;
        let mut conn = RedisConn {
            reader: BufReader::new(stream),
        };
        if let Some(pw) = password.filter(|s| !s.is_empty()) {
            let resp = match user.filter(|s| !s.is_empty()) {
                Some(u) => conn.cmd(&["AUTH", u, pw]).await?,
                None => conn.cmd(&["AUTH", pw]).await?,
            };
            if let RespValue::Error(e) = resp {
                return Err(format!("Redis AUTH failed: {e}"));
            }
        }
        if let Some(idx) = db.filter(|&d| d > 0) {
            let idx_str = idx.to_string();
            let resp = conn.cmd(&["SELECT", &idx_str]).await?;
            if let RespValue::Error(e) = resp {
                return Err(format!("Redis SELECT {idx} failed: {e}"));
            }
        }
        Ok(conn)
    }

    pub async fn cmd(&mut self, args: &[&str]) -> Result<RespValue, String> {
        let frame = encode_command(args);
        self.reader
            .get_mut()
            .write_all(&frame)
            .await
            .map_err(|e| format!("redis write error: {e}"))?;
        read_resp(&mut self.reader).await
    }
}

/// Split a Redis console command line into tokens, honoring single and double
/// quotes.
pub(crate) fn tokenize_command(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => {
                quote = None;
            }
            Some(_) => {
                if c == '\\'
                    && let Some(next) = chars.next()
                {
                    cur.push(next);
                } else {
                    cur.push(c);
                }
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn encodes_and_decodes_resp2_frames() {
        let encoded = encode_command(&["SET", "greeting", "hello world"]);
        assert_eq!(
            String::from_utf8(encoded).unwrap(),
            "*3\r\n$3\r\nSET\r\n$8\r\ngreeting\r\n$11\r\nhello world\r\n"
        );

        let rt = tokio::runtime::Runtime::new().unwrap();
        let raw = b"*4\r\n+OK\r\n:42\r\n$3\r\nfoo\r\n$-1\r\n";
        let mut reader = Cursor::new(&raw[..]);
        let decoded = rt.block_on(read_resp(&mut reader)).unwrap();
        assert_eq!(
            decoded,
            RespValue::Array(vec![
                RespValue::SimpleString("OK".into()),
                RespValue::Integer(42),
                RespValue::BulkString(b"foo".to_vec()),
                RespValue::Null,
            ])
        );
    }

    #[test]
    fn converts_hash_array_to_ordered_object_and_tokenizes_quotes() {
        let hash = RespValue::Array(vec![
            RespValue::BulkString(b"b".to_vec()),
            RespValue::BulkString(b"2".to_vec()),
            RespValue::BulkString(b"a".to_vec()),
            RespValue::BulkString(b"1".to_vec()),
        ]);
        let obj = hash.into_hash_object();
        assert_eq!(obj.render(), "{\"b\":\"2\",\"a\":\"1\"}");

        let tokens = tokenize_command("SET \"my key\" 'hello world'");
        assert_eq!(tokens, vec!["SET", "my key", "hello world"]);
    }
}
