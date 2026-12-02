//! Minimal, self-contained BSON encoder/decoder and MongoDB `OP_MSG` (2013)
//! wire framer mapping directly into [`DataValue`].
//!
//! Preserves MongoDB-native types (`ObjectId`, `Decimal128`, UTC `DateTime`,
//! `Uuid` subtype 0x04, `Blob`, nested `Object`, `Array`) without SQL
//! emulation or vendor SDK leakage.

use chrono::{DateTime, Utc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::model::{DataValue, Obj};

const OP_MSG: i32 = 2013;

pub(crate) fn encode_document(obj: &Obj) -> Vec<u8> {
    let mut body = Vec::new();
    for (key, val) in obj.iter() {
        encode_element(&mut body, key, val);
    }
    body.push(0x00);
    let total_len = (4 + body.len()) as i32;
    let mut doc = Vec::with_capacity(total_len as usize);
    doc.extend_from_slice(&total_len.to_le_bytes());
    doc.extend_from_slice(&body);
    doc
}

fn encode_cstring(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0x00);
}

fn encode_element(buf: &mut Vec<u8>, key: &str, val: &DataValue) {
    match val {
        DataValue::Float(f) => {
            buf.push(0x01);
            encode_cstring(buf, key);
            buf.extend_from_slice(&f.to_le_bytes());
        }
        DataValue::Text(s) => {
            buf.push(0x02);
            encode_cstring(buf, key);
            let len = (s.len() + 1) as i32;
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
            buf.push(0x00);
        }
        DataValue::Object(o) => {
            buf.push(0x03);
            encode_cstring(buf, key);
            buf.extend_from_slice(&encode_document(o));
        }
        DataValue::Array(items) => {
            buf.push(0x04);
            encode_cstring(buf, key);
            let arr_obj = Obj::from_pairs(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (i.to_string(), v.clone())),
            );
            buf.extend_from_slice(&encode_document(&arr_obj));
        }
        DataValue::Blob(bytes) => {
            buf.push(0x05);
            encode_cstring(buf, key);
            buf.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
            buf.push(0x00);
            buf.extend_from_slice(bytes);
        }
        DataValue::Uuid(u) => {
            buf.push(0x05);
            encode_cstring(buf, key);
            buf.extend_from_slice(&16_i32.to_le_bytes());
            buf.push(0x04);
            buf.extend_from_slice(u.as_bytes());
        }
        DataValue::Custom(c)
            if c.provider.as_ref() == "mongodb" && c.tag == "ObjectId" && c.data.len() == 12 =>
        {
            buf.push(0x07);
            encode_cstring(buf, key);
            buf.extend_from_slice(&c.data);
        }
        DataValue::Custom(c)
            if c.provider.as_ref() == "mongodb" && c.tag == "Decimal128" && c.data.len() == 16 =>
        {
            buf.push(0x13);
            encode_cstring(buf, key);
            buf.extend_from_slice(&c.data);
        }
        DataValue::Bool(b) => {
            buf.push(0x08);
            encode_cstring(buf, key);
            buf.push(u8::from(*b));
        }
        DataValue::DateTime(dt) => {
            buf.push(0x09);
            encode_cstring(buf, key);
            buf.extend_from_slice(&dt.timestamp_millis().to_le_bytes());
        }
        DataValue::Null => {
            buf.push(0x0A);
            encode_cstring(buf, key);
        }
        DataValue::Int(i) => {
            if let Ok(i32_val) = i32::try_from(*i) {
                buf.push(0x10);
                encode_cstring(buf, key);
                buf.extend_from_slice(&i32_val.to_le_bytes());
            } else {
                buf.push(0x12);
                encode_cstring(buf, key);
                buf.extend_from_slice(&i.to_le_bytes());
            }
        }
        DataValue::UInt(u) => {
            buf.push(0x12);
            encode_cstring(buf, key);
            buf.extend_from_slice(&(*u as i64).to_le_bytes());
        }
        other => {
            let text = other.full_text();
            buf.push(0x02);
            encode_cstring(buf, key);
            let len = (text.len() + 1) as i32;
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend_from_slice(text.as_bytes());
            buf.push(0x00);
        }
    }
}

pub(crate) fn decode_document(bytes: &[u8]) -> Result<Obj, String> {
    let (obj, _) = decode_doc_at(bytes, 0)?;
    Ok(obj)
}

fn decode_doc_at(bytes: &[u8], start: usize) -> Result<(Obj, usize), String> {
    if start + 4 > bytes.len() {
        return Err("truncated BSON document header".to_string());
    }
    let len = i32::from_le_bytes(bytes[start..start + 4].try_into().unwrap()) as usize;
    if len < 5 || start + len > bytes.len() {
        return Err(format!("invalid BSON document length {len}"));
    }
    let end = start + len - 1;
    let mut pos = start + 4;
    let mut entries = Vec::new();
    while pos < end {
        let tag = bytes[pos];
        pos += 1;
        let nul = bytes[pos..end]
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| "unterminated BSON element key".to_string())?;
        let key = std::str::from_utf8(&bytes[pos..pos + nul])
            .map_err(|e| format!("invalid UTF-8 BSON key: {e}"))?
            .to_string();
        pos += nul + 1;

        let val = match tag {
            0x01 => {
                let f = f64::from_le_bytes(take(bytes, &mut pos, 8)?);
                DataValue::Float(f)
            }
            0x02 | 0x0D | 0x0E => {
                let slen = i32::from_le_bytes(take(bytes, &mut pos, 4)?) as usize;
                if slen == 0 || pos + slen > end {
                    return Err("truncated BSON string".to_string());
                }
                let s = String::from_utf8_lossy(&bytes[pos..pos + slen - 1]).into_owned();
                pos += slen;
                DataValue::from_string(s)
            }
            0x03 => {
                let (sub, next) = decode_doc_at(bytes, pos)?;
                pos = next;
                DataValue::object(sub)
            }
            0x04 => {
                let (sub, next) = decode_doc_at(bytes, pos)?;
                pos = next;
                DataValue::array(sub.iter().map(|(_, v)| v.clone()))
            }
            0x05 => {
                let blen = i32::from_le_bytes(take(bytes, &mut pos, 4)?) as usize;
                if pos + 1 + blen > end {
                    return Err("truncated BSON binary".to_string());
                }
                let subtype = bytes[pos];
                pos += 1;
                let data = &bytes[pos..pos + blen];
                pos += blen;
                if subtype == 0x04 && data.len() == 16 {
                    DataValue::Uuid(uuid::Uuid::from_bytes(data.try_into().unwrap()))
                } else {
                    DataValue::blob(data.to_vec())
                }
            }
            0x07 => {
                let oid = take::<12>(bytes, &mut pos, 12)?;
                DataValue::custom("mongodb", "ObjectId", oid.to_vec())
            }
            0x08 => {
                let b = take::<1>(bytes, &mut pos, 1)?[0] != 0;
                DataValue::Bool(b)
            }
            0x09 => {
                let ms = i64::from_le_bytes(take(bytes, &mut pos, 8)?);
                let dt = DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default();
                DataValue::DateTime(dt)
            }
            0x0A | 0x06 | 0x7F | 0xFF => DataValue::Null,
            0x10 => {
                let i = i32::from_le_bytes(take(bytes, &mut pos, 4)?);
                DataValue::Int(i as i64)
            }
            0x11 | 0x12 => {
                let i = i64::from_le_bytes(take(bytes, &mut pos, 8)?);
                DataValue::Int(i)
            }
            0x13 => {
                let dec = take::<16>(bytes, &mut pos, 16)?;
                DataValue::custom("mongodb", "Decimal128", dec.to_vec())
            }
            other => return Err(format!("unsupported BSON element tag 0x{other:02x}")),
        };
        entries.push((key, val));
    }
    Ok((Obj::from_pairs(entries), start + len))
}

fn take<const N: usize>(bytes: &[u8], pos: &mut usize, n: usize) -> Result<[u8; N], String> {
    if *pos + n > bytes.len() {
        return Err("unexpected end of BSON buffer".to_string());
    }
    let slice = &bytes[*pos..*pos + n];
    *pos += n;
    Ok(slice.try_into().unwrap())
}

pub(crate) struct MongoConn {
    stream: TcpStream,
    next_req_id: i32,
}

impl MongoConn {
    pub async fn connect(host: &str, port: u16) -> Result<Self, String> {
        let stream = TcpStream::connect((host, port))
            .await
            .map_err(|e| format!("cannot connect to MongoDB {host}:{port}: {e}"))?;
        Ok(MongoConn {
            stream,
            next_req_id: 1,
        })
    }

    /// Execute one MongoDB command document via `OP_MSG` (opcode 2013) and
    /// return the server's BSON reply document.
    pub async fn command(
        &mut self,
        db: &str,
        mut cmd: Vec<(String, DataValue)>,
    ) -> Result<Obj, String> {
        cmd.push(("$db".to_string(), DataValue::text(db)));
        let doc_bytes = encode_document(&Obj::from_pairs(cmd));
        let req_id = self.next_req_id;
        self.next_req_id = self.next_req_id.wrapping_add(1);

        let total_len = (16 + 4 + 1 + doc_bytes.len()) as i32;
        let mut frame = Vec::with_capacity(total_len as usize);
        frame.extend_from_slice(&total_len.to_le_bytes());
        frame.extend_from_slice(&req_id.to_le_bytes());
        frame.extend_from_slice(&0_i32.to_le_bytes()); // responseTo
        frame.extend_from_slice(&OP_MSG.to_le_bytes());
        frame.extend_from_slice(&0_u32.to_le_bytes()); // flags
        frame.push(0x00); // section kind 0 (body)
        frame.extend_from_slice(&doc_bytes);

        self.stream
            .write_all(&frame)
            .await
            .map_err(|e| format!("MongoDB write error: {e}"))?;

        let mut hdr = [0u8; 16];
        self.stream
            .read_exact(&mut hdr)
            .await
            .map_err(|e| format!("MongoDB read header error: {e}"))?;
        let resp_len = i32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
        let op_code = i32::from_le_bytes(hdr[12..16].try_into().unwrap());
        if op_code != OP_MSG || resp_len < 26 {
            return Err(format!("unexpected MongoDB reply opcode {op_code}"));
        }
        let mut payload = vec![0u8; resp_len - 16];
        self.stream
            .read_exact(&mut payload)
            .await
            .map_err(|e| format!("MongoDB read payload error: {e}"))?;
        // Skip 4-byte flags + 1-byte section kind 0
        let reply = decode_document(&payload[5..])?;
        if let Some(DataValue::Float(ok)) = reply.get("ok")
            && *ok == 0.0
        {
            let msg = reply
                .get("errmsg")
                .map(DataValue::full_text)
                .unwrap_or_else(|| "MongoDB command failed".to_string());
            return Err(msg);
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_bson_object_id_uuid_datetime_and_nested_documents() {
        let oid = DataValue::custom(
            "mongodb",
            "ObjectId",
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        );
        let dec128 = DataValue::custom("mongodb", "Decimal128", vec![0xAA; 16]);
        let uid =
            DataValue::Uuid(uuid::Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap());
        let ts =
            DataValue::DateTime(DateTime::<Utc>::from_timestamp_millis(1_700_000_000_000).unwrap());
        let doc = Obj::from_pairs([
            ("_id".into(), oid.clone()),
            ("price".into(), dec128.clone()),
            ("uid".into(), uid.clone()),
            ("created".into(), ts.clone()),
            ("active".into(), DataValue::Bool(true)),
            ("count".into(), DataValue::Int(42)),
            (
                "tags".into(),
                DataValue::array([DataValue::text("a"), DataValue::text("b")]),
            ),
            (
                "meta".into(),
                DataValue::object(Obj::from_pairs([("k".into(), DataValue::text("v"))])),
            ),
        ]);
        let bytes = encode_document(&doc);
        let decoded = decode_document(&bytes).expect("decode");
        assert_eq!(decoded.get("_id"), Some(&oid));
        assert_eq!(decoded.get("price"), Some(&dec128));
        assert_eq!(decoded.get("uid"), Some(&uid));
        assert_eq!(decoded.get("created"), Some(&ts));
        assert_eq!(decoded.get("active"), Some(&DataValue::Bool(true)));
        assert_eq!(decoded.get("count"), Some(&DataValue::Int(42)));
        assert_eq!(
            decoded.get("tags"),
            Some(&DataValue::array([
                DataValue::text("a"),
                DataValue::text("b")
            ]))
        );
    }
}
