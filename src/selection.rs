//! Order is the user's selection order, not timestamp order. New rows can
//! appear while the user is selecting. Never address a record by its row.
use crate::{Result, history::Summary};
#[derive(Clone, Debug, Default)]
pub struct Picks {
    pub active: bool,
    ids: Vec<String>,
    anchor: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Empty,
    Missing,
    Mixed,
    Files(usize),
    Images,
    Text { plain: bool },
    Single,
}
impl Picks {
    pub fn start(&mut self) {
        *self = Self {
            active: true,
            ..Self::default()
        }
    }
    pub fn stop(&mut self) {
        *self = Self::default()
    }
    pub fn ids(&self) -> &[String] {
        &self.ids
    }
    pub fn index(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|s| s == id).map(|i| i + 1)
    }
    pub fn select(&mut self, id: &str, extend: bool, visible: &[&str]) -> Result<()> {
        self.active = true;
        if extend
            && let Some(anchor) = self.anchor.as_ref()
            && let Some(a) = visible.iter().position(|s| *s == anchor)
            && let Some(b) = visible.iter().position(|s| *s == id)
        {
            let mut new = self.ids.clone();
            for step in 0..=a.abs_diff(b) {
                let k = visible[if a <= b { a + step } else { a - step }];
                if !new.iter().any(|e| e == k) {
                    new.push(k.into())
                }
                if new.len() > 128 {
                    return Err("一次最多选择 128 条 · Select up to 128 items".into());
                }
            }
            self.ids = new;
            return Ok(());
        }
        if let Some(i) = self.index(id) {
            self.ids.remove(i - 1);
            self.anchor = self.ids.last().cloned()
        } else if self.ids.len() >= 128 {
            return Err("一次最多选择 128 条 · Select up to 128 items".into());
        } else {
            self.ids.push(id.to_owned());
            self.anchor = Some(id.to_owned())
        }
        Ok(())
    }
    pub fn action(&self, history: &[Summary]) -> Action {
        if self.ids.is_empty() {
            return Action::Empty;
        }
        let mut files = 0;
        let mut images = 0;
        let mut text = 0;
        let mut plain = false;
        let mut opaque = false;
        for id in &self.ids {
            let Some(row) = history.iter().find(|r| &r.id == id) else {
                return Action::Missing;
            };
            if let Some(f) = &row.files {
                files += f.items().len()
            } else if row.image {
                images += 1
            } else {
                text += 1;
                plain |= row.rich && !row.info.combinable;
                opaque |= row.content.is_empty();
            }
        }
        if files > 0 && text + images == 0 {
            return Action::Files(files);
        }
        if self.ids.len() == 1 {
            return Action::Single;
        }
        if images == self.ids.len() {
            return Action::Images;
        }
        if text == self.ids.len() && !opaque {
            return Action::Text { plain };
        }
        Action::Mixed
    }
}
