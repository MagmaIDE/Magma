//! Icon gallery overlay: every bundled asset at real sizes in the live
//! theme — the visual validation surface for the icon system.

use std::rc::Rc;

use slint::{ModelRc, VecModel};

use crate::{AppState, AppWindow, GalleryEntry, GalleryRow};

/// Row width of the gallery grid.
const PER_ROW: usize = 8;

pub(super) fn open(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    let Some(app) = weak.upgrade() else {
        return;
    };
    let mut pairs: Vec<(&'static str, &'static str)> = Vec::new();
    for (group, names) in crate::icons::registry_groups() {
        for name in names {
            pairs.push((group, name));
        }
    }

    let mut rows: Vec<GalleryRow> = Vec::new();
    for chunk in pairs.chunks(PER_ROW) {
        // Only the first row of a group repeats the section header.
        let group = chunk.first().map(|(g, _)| *g).unwrap_or("");
        let header = if rows
            .last()
            .is_some_and(|r: &GalleryRow| r.group.as_str() == group)
        {
            ""
        } else {
            group
        };
        let entries: Vec<GalleryEntry> = chunk
            .iter()
            .map(|(g, name)| GalleryEntry {
                name: format!("{g}/{name}").into(),
                brand: *g == "tech",
            })
            .collect();
        rows.push(GalleryRow {
            group: header.into(),
            entries: ModelRc::from(Rc::new(VecModel::from(entries))),
        });
    }

    app.set_gallery_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
    app.set_gallery_visible(true);
    s.gallery_visible = true;
}
