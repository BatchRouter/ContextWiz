use egui::{Event, Key, Modifiers, Ui};

use super::rows::Row;

/// Parse the same human-readable combinations the host displays. Match
/// modifiers exactly, so Ctrl+Shift+X cannot accidentally trigger Ctrl+X.
fn parse(shortcut: &str) -> Option<(Modifiers, Key)> {
    let mut parts = shortcut.rsplit('+');
    let key = parts.next()?.trim();
    let key = Key::from_name(key).or_else(|| Key::from_name(&key.to_ascii_uppercase()))?;
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "cmd" | "command" => modifiers.command = true,
            "alt" | "option" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            _ => return None,
        }
    }
    Some((modifiers, key))
}

fn shortcut_event(event: &Event, want: Modifiers, key: Key) -> bool {
    match event {
        Event::Key {
            key: actual,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => *actual == key && modifiers.matches_exact(want),
        // Some integrations convert these combinations into clipboard events.
        Event::Copy | Event::Cut | Event::Paste(_)
            if want == Modifiers::CTRL || want == Modifiers::COMMAND =>
        {
            matches!(
                (event, key),
                (Event::Copy, Key::C) | (Event::Cut, Key::X) | (Event::Paste(_), Key::V)
            )
        }
        _ => false,
    }
}

pub(super) fn shortcut(ui: &Ui, rows: &[Row<'_>], nav: &Navigation) -> Option<String> {
    let query = nav.query.to_lowercase();
    ui.input_mut(|input| {
        for row in rows
            .iter()
            .filter(|row| row.enabled && !row.shortcut.is_empty())
        {
            // A filtered view or an open group must not dispatch a hidden
            // command. At the root, shortcuts for submenu items still work.
            if !query.is_empty() {
                if !row.matches(&query) {
                    continue;
                }
            } else if !nav.group.is_empty() && row.group != nav.group {
                continue;
            }
            let Some((modifiers, key)) = parse(row.shortcut) else {
                continue;
            };
            // Text belongs to search. Enter/Space belong to the focused row
            // once navigation starts, even if another row has that shortcut.
            if modifiers.is_none() {
                let at_start = nav.cursor.is_none() && nav.query.is_empty() && nav.group.is_empty();
                let function_key = key
                    .name()
                    .strip_prefix('F')
                    .is_some_and(|number| number.parse::<u8>().is_ok());
                if !(function_key
                    || key == Key::Delete
                    || at_start && matches!(key, Key::Enter | Key::Space))
                {
                    continue;
                }
            }
            if let Some(index) = input
                .events
                .iter()
                .position(|event| shortcut_event(event, modifiers, key))
            {
                input.events.remove(index);
                return Some(row.id.to_string());
            }
        }
        None
    })
}

#[derive(Default, Clone)]
pub(super) struct Navigation {
    pub frame: u64,
    pub group: String,
    pub query: String,
    pub cursor: Option<usize>,
}

impl Navigation {
    pub fn enter(&mut self, group: &str) {
        self.group = group.to_owned();
        self.cursor = None;
    }

    pub fn search(&mut self, ui: &Ui) {
        ui.input_mut(|input| {
            // A space press may produce both a key event and a text event.
            // Keep spaces in multi-word searches, but leave a focused menu
            // row's Space key for navigation.
            let activate_space =
                self.cursor.is_some() && self.query.is_empty() && input.key_pressed(Key::Space);
            let modified = input.modifiers.command || input.modifiers.ctrl || input.modifiers.alt;
            if !modified {
                if !self.query.is_empty() {
                    // egui also activates a focused button on Space. Consume
                    // the key while keeping the accompanying text below.
                    input.consume_key(Modifiers::NONE, Key::Space);
                }
                input.events.retain(|event| {
                    let Event::Text(text) = event else {
                        return true;
                    };
                    if activate_space && text == " " {
                        return false;
                    }
                    for c in text.chars().filter(|ch| !ch.is_control()) {
                        if self.query.len() < 128 {
                            self.query.push(c);
                        }
                    }
                    self.cursor = None;
                    false
                });
            }
            if !self.query.is_empty() {
                if input.consume_key(Modifiers::NONE, Key::Backspace) {
                    self.query.pop();
                    self.cursor = None;
                }
                if input.consume_key(Modifiers::NONE, Key::Escape) {
                    self.query.clear();
                    self.cursor = None;
                }
            } else if !self.group.is_empty()
                && (input.consume_key(Modifiers::NONE, Key::ArrowLeft)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
                    || input.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.enter("");
            }
        });
    }

    /// The returned index should be activated/opened by the renderer.
    pub fn navigate(&mut self, ui: &Ui, entries: &[Row<'_>], root: bool) -> Option<usize> {
        let enabled = |row: &Row<'_>| row.enabled || root && !row.group.is_empty();
        let indices: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, row)| enabled(row))
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            self.cursor = None;
            return None;
        }
        let current = indices.iter().position(|i| Some(*i) == self.cursor);
        ui.input_mut(|input| {
            let mut key =
                |k| input.consume_key(Modifiers::NONE, k) || input.consume_key(Modifiers::SHIFT, k);
            if key(Key::ArrowDown) {
                self.cursor = Some(indices[current.map_or(0, |i| (i + 1) % indices.len())]);
            } else if key(Key::ArrowUp) {
                self.cursor =
                    Some(indices[(current.unwrap_or(0) + indices.len() - 1) % indices.len()]);
            } else if key(Key::Home) {
                self.cursor = indices.first().copied();
            } else if key(Key::End) {
                self.cursor = indices.last().copied();
            } else if current.is_none() {
                self.cursor =
                    (!self.query.is_empty() || !self.group.is_empty()).then_some(indices[0]);
            }
            let index = self.cursor.unwrap_or(indices[0]);
            let group = root && !entries[index].group.is_empty();
            if self.cursor.is_some()
                && (key(Key::Enter) || self.query.is_empty() && key(Key::Space))
                || group && key(Key::ArrowRight)
            {
                Some(index)
            } else {
                None
            }
        })
    }
}
