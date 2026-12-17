//! Folded-stack flamegraph tree builder and hotspot aggregator.

use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlameNode {
    pub name: String,
    pub self_samples: u64,
    pub total_samples: u64,
    pub children: Vec<FlameNode>,
}

impl FlameNode {
    fn insert(&mut self, frames: &[&str], count: u64) {
        self.total_samples += count;
        let Some((&first, rest)) = frames.split_first() else {
            self.self_samples += count;
            return;
        };
        if let Some(child) = self.children.iter_mut().find(|c| c.name == first) {
            child.insert(rest, count);
        } else {
            let mut child = FlameNode {
                name: first.to_string(),
                self_samples: 0,
                total_samples: 0,
                children: Vec::new(),
            };
            child.insert(rest, count);
            self.children.push(child);
        }
    }

    fn sort_descending(&mut self) {
        self.children
            .sort_by(|a, b| b.total_samples.cmp(&a.total_samples).then(a.name.cmp(&b.name)));
        for c in &mut self.children {
            c.sort_descending();
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProfileReport {
    pub title: String,
    pub total_samples: u64,
    pub root: FlameNode,
    pub self_totals: HashMap<String, u64>,
}

impl ProfileReport {
    /// Parse folded stacks (`frame1;frame2;leaf <count>`).
    pub fn parse_folded_stacks(title: impl Into<String>, text: &str) -> Self {
        let mut root = FlameNode {
            name: "root".into(),
            self_samples: 0,
            total_samples: 0,
            children: Vec::new(),
        };
        let mut self_totals: HashMap<String, u64> = HashMap::new();
        let mut total_samples = 0u64;

        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((stack, count_str)) = line.rsplit_once(' ') else {
                continue;
            };
            let Ok(count) = count_str.trim().parse::<u64>() else {
                continue;
            };
            let frames: Vec<&str> = stack.split(';').filter(|f| !f.is_empty()).collect();
            if frames.is_empty() || count == 0 {
                continue;
            }
            if let Some(&leaf) = frames.last() {
                *self_totals.entry(leaf.to_string()).or_insert(0) += count;
            }
            root.insert(&frames, count);
            total_samples += count;
        }
        root.sort_descending();

        Self {
            title: title.into(),
            total_samples,
            root,
            self_totals,
        }
    }

    /// Top `limit` functions by self samples: `(name, samples, percent)`.
    pub fn top_hotspots(&self, limit: usize) -> Vec<(String, u64, f64)> {
        let mut items: Vec<(String, u64)> = self
            .self_totals
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        items.truncate(limit);
        let denom = self.total_samples.max(1) as f64;
        items
            .into_iter()
            .map(|(name, samples)| (name, samples, (samples as f64 / denom) * 100.0))
            .collect()
    }

    pub fn render_text_report(&self, limit: usize) -> String {
        let mut out = format!(
            "Profile Report: {} ({} samples)\n\nTop Hotspots (self time):\n",
            self.title, self.total_samples
        );
        for (name, samples, pct) in self.top_hotspots(limit) {
            let bars = ((pct / 5.0).round() as usize).clamp(1, 20);
            let bar: String = "█".repeat(bars);
            out.push_str(&format!("{pct:5.1}%  {samples:>8}  {bar:<20}  {name}\n"));
        }
        out
    }
}
