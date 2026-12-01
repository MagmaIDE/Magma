//! Loads a source's completion catalog off the foreground thread.

use std::sync::Arc;

use crate::runtime::BackgroundEvent;
use crate::state::Editor;

use super::DbEvent;

pub(crate) fn dispatch(editor: &mut Editor, source_id: u64) {
    let Some(completion) = editor
        .db
        .sessions
        .get(&source_id)
        .and_then(|session| session.capabilities().completion.clone())
    else {
        return;
    };
    match editor.background.as_ref() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                logging::LogErr::log_warn(sender.send(BackgroundEvent::Db(DbEvent::Catalog {
                    source_id,
                    catalog: completion.catalog(),
                })));
            });
        }
        None => {
            if let Ok(catalog) = completion.catalog() {
                editor.db.catalogs.insert(source_id, Arc::new(catalog));
            }
        }
    }
}
