//! The find bar (in-buffer search/replace) and project search.  Buffer
//! search routes through the kernel's `search-buffer`/`replace-*` commands;
//! project search scans the walk's files and publishes hits to
//! `search.results`, the Search panel's own model.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use slint::ComponentHandle;

use crate::{AppState, AppWindow, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_changed(move || {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                s.find_query = a.get_find_bar_query().to_string();
            }
            let query = s.find_query.clone();
            find_in_buffer(&mut s, &query);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_next(move || {
            let mut s = state.borrow_mut();
            let _ = execute_command(&mut s.editor, "repeat-search", &HashMap::new());
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_prev(move || {
            let mut s = state.borrow_mut();
            let _ = execute_command(&mut s.editor, "reverse-search", &HashMap::new());
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_replace_next(move || {
            let mut s = state.borrow_mut();
            run_replace(&weak, &mut s, false);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_replace_all(move || {
            let mut s = state.borrow_mut();
            run_replace(&weak, &mut s, true);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        app.on_find_bar_toggle_replace(move || {
            let mut s = state.borrow_mut();
            s.find_replace_visible = !s.find_replace_visible;
            s.editor.frame_dirty = true;
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_toggle_regex(move || {
            let mut s = state.borrow_mut();
            s.find_regex = !s.find_regex;
            let query = s.find_query.clone();
            find_in_buffer(&mut s, &query);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_toggle_case(move || {
            let mut s = state.borrow_mut();
            s.find_case_sensitive = !s.find_case_sensitive;
            let query = s.find_query.clone();
            find_in_buffer(&mut s, &query);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_toggle_whole_word(move || {
            let mut s = state.borrow_mut();
            s.find_whole_word = !s.find_whole_word;
            let query = s.find_query.clone();
            find_in_buffer(&mut s, &query);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_preview_in_files(move || {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                s.find_replacement = a.get_find_bar_replacement().to_string();
            }
            let mut args = HashMap::new();
            args.insert("pattern".to_string(), ArgValue::String(s.find_query.clone()));
            args.insert(
                "replacement".to_string(),
                ArgValue::String(s.find_replacement.clone()),
            );
            args.insert("regex".to_string(), ArgValue::Boolean(s.find_regex));
            args.insert(
                "case_sensitive".to_string(),
                ArgValue::Boolean(s.find_case_sensitive),
            );
            args.insert(
                "whole_word".to_string(),
                ArgValue::Boolean(s.find_whole_word),
            );
            match execute_command(&mut s.editor, "workspace-replace-preview", &args) {
                Ok(()) => {
                    s.find_has_error = false;
                    s.bottom = 3; // Find results panel
                }
                Err(e) => {
                    s.find_has_error = true;
                    s.find_match_text = e;
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_replace_in_files(move || {
            let mut s = state.borrow_mut();
            if let Some(a) = weak.upgrade() {
                s.find_replacement = a.get_find_bar_replacement().to_string();
            }
            let mut args = HashMap::new();
            args.insert("pattern".to_string(), ArgValue::String(s.find_query.clone()));
            args.insert(
                "replacement".to_string(),
                ArgValue::String(s.find_replacement.clone()),
            );
            args.insert("regex".to_string(), ArgValue::Boolean(s.find_regex));
            args.insert(
                "case_sensitive".to_string(),
                ArgValue::Boolean(s.find_case_sensitive),
            );
            args.insert(
                "whole_word".to_string(),
                ArgValue::Boolean(s.find_whole_word),
            );
            match execute_command(&mut s.editor, "workspace-replace-apply", &args) {
                Ok(()) => s.find_has_error = false,
                Err(e) => {
                    s.find_has_error = true;
                    s.find_match_text = e;
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_find_bar_close(move || {
            let mut s = state.borrow_mut();
            s.find_visible = false;
            let _ = execute_command(&mut s.editor, "search-clear", &HashMap::new());
            refresh(&weak, &mut s);
        });
    }
}

fn find_in_buffer(s: &mut AppState, pattern: &str) {
    let mut args = HashMap::new();
    args.insert("pattern".to_string(), ArgValue::String(pattern.to_string()));
    if s.find_regex {
        args.insert("regex".to_string(), ArgValue::Boolean(true));
    }
    if s.find_case_sensitive {
        args.insert("case_sensitive".to_string(), ArgValue::Boolean(true));
    }
    if s.find_whole_word {
        args.insert("whole_word".to_string(), ArgValue::Boolean(true));
    }
    match execute_command(&mut s.editor, "search-buffer", &args) {
        Ok(()) => {
            s.find_has_error = false;
            s.find_match_text = match s.editor.search.last_match_count {
                0 => "no matches".into(),
                1 => "1 match".into(),
                n => format!("{n} matches"),
            };
        }
        // An invalid pattern is a find-bar condition, not a status error.
        Err(e) => {
            s.find_has_error = true;
            s.find_match_text = e;
        }
    }
}

fn run_replace(weak: &slint::Weak<AppWindow>, s: &mut AppState, all: bool) {
    if let Some(a) = weak.upgrade() {
        s.find_replacement = a.get_find_bar_replacement().to_string();
    }
    let mut args = HashMap::new();
    args.insert(
        "pattern".to_string(),
        ArgValue::String(s.find_query.clone()),
    );
    args.insert(
        "replacement".to_string(),
        ArgValue::String(s.find_replacement.clone()),
    );
    if s.find_regex {
        args.insert("regex".to_string(), ArgValue::Boolean(true));
    }
    if s.find_case_sensitive {
        args.insert("case_sensitive".to_string(), ArgValue::Boolean(true));
    }
    if s.find_whole_word {
        args.insert("whole_word".to_string(), ArgValue::Boolean(true));
    }
    let command = if all { "replace-all" } else { "replace-next" };
    match execute_command(&mut s.editor, command, &args) {
        Ok(()) => s.find_has_error = false,
        Err(e) => {
            s.find_has_error = true;
            s.find_match_text = e;
        }
    }
    let query = s.find_query.clone();
    find_in_buffer(s, &query);
}
