//! What a game's page says besides what its store's own summary does: whether this computer
//! is strong enough for it, what its store ticks off (subtitles, sound, controllers), and what
//! its files say it is made with. All of it is Crumpet Fetch's to tell (`needs`, `marks`,
//! `made`); here it is asked for once the page has the rest, and shown.

use crate::{i18n, App, AppWindow, Note, Store, Tone};
use crumpet_fetch::computer::Computer;
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use crumpet_fetch::needs::{Answer, Verdict};
use crumpet_fetch::platform::Os;
use crumpet_fetch::{made, source::steam};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// What was found out of the game whose page is open.
#[derive(Debug, Clone, Default)]
pub(crate) struct Looked {
    pub strength: Option<Answer>,
    /// Each with the name of its group, in English.
    pub notes: Vec<(&'static str, Vec<&'static str>)>,
}

impl App {
    pub(crate) fn look_into(self: &Arc<Self>, game: AppSummary, others: &[AppId]) {
        let this = self.asked.load(SeqCst);
        let ids: Vec<AppId> = std::iter::once(game.id.clone()).chain(others.iter().cloned()).collect();
        self.job(
            move |app| match app.demo {
                true => crate::demo::looked(&game.id),
                false => app.looked_into(&ids),
            },
            move |app, ui, looked| {
                // (Another game's page may be open by now.)
                if app.asked.load(SeqCst) == this {
                    app.show_looked(ui, looked);
                }
            },
        );
    }

    fn looked_into(&self, ids: &[AppId]) -> Looked {
        let here = ids.iter().find_map(|id| self.game(&id.to_string()));
        // (Only Steam says what a game asks for, and ticks these off.)
        let at_steam = ids.iter().find(|id| id.source == SourceKind::Steam);
        let mut notes: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
        for mark in at_steam.map(|id| self.catalog.marks(id)).unwrap_or_default() {
            let group = mark.group().label();
            match notes.iter_mut().find(|(name, _)| *name == group) {
                Some((_, marks)) => marks.push(mark.label()),
                None => notes.push((group, vec![mark.label()])),
            }
        }
        let installed = here.as_ref().and_then(|game| game.copies.iter().find(|copy| copy.installed));
        let folder = installed.filter(|copy| copy.through.is_none()).and_then(|copy| self.folder_of(&copy.id));
        if let Some(folder) = folder {
            let groups = made::of_folder(&folder).groups();
            notes.extend(
                groups.into_iter().filter(|(kind, _)| !kind.is_technical()).map(|(k, names)| (k.label(), names)),
            );
        }
        let strength = at_steam.filter(|_| self.platform.os != Os::Android).and_then(|id| {
            let needs = self.catalog.needs(id)?;
            let here = self.roomiest()?;
            // (The room of one that is installed is taken already.)
            let needs = if installed.is_some() { needs.once_installed() } else { needs };
            Some(needs.on(&here))
        });
        Looked { strength, notes }
    }

    fn folder_of(&self, id: &AppId) -> Option<PathBuf> {
        let library = self.library.lock().unwrap();
        let program = library.0.installed(&id.to_string()).and_then(|entry| entry.path.clone()).map(PathBuf::from);
        drop(library);
        let libraries = steam::default_libraries(self.platform.os);
        crumpet_fetch_install::install::game_folder(&self.dirs, &libraries, id, program.as_deref())
    }

    /// This computer, with the room there is where Steam has the most of it: which of its
    /// folders a game goes to is asked there.
    fn roomiest(&self) -> Option<Computer> {
        let libraries = steam::default_libraries(self.platform.os).into_iter().filter(|folder| folder.is_dir());
        let mut folders: Vec<PathBuf> = libraries.collect();
        if folders.is_empty() {
            folders.push(self.dirs.applications.clone());
        }
        let each = folders.iter().filter_map(|folder| Computer::here(&self.platform, folder));
        each.max_by_key(|computer| computer.free)
    }

    pub(crate) fn show_looked(&self, ui: &AppWindow, looked: Looked) {
        let store = ui.global::<Store>();
        let said = looked.strength.as_ref().map(|answer| answer.said(&|text| i18n::tr(text)));
        store.set_run_title(said.as_ref().map(|said| said.title.as_str()).unwrap_or_default().into());
        store.set_run_note(said.as_ref().map(|said| said.note.as_str()).unwrap_or_default().into());
        store.set_run_tone(match said.as_ref().map(|said| said.verdict) {
            Some(Verdict::Enough) => Tone::Good,
            Some(Verdict::NotEnough) => Tone::Poor,
            _ => Tone::Plain,
        });
        let lines: Vec<SharedString> = said.into_iter().flat_map(|said| said.lines).map(Into::into).collect();
        store.set_run_lines(ModelRc::new(VecModel::from(lines)));
        let note = |(group, names): &(&str, Vec<&str>)| Note {
            name: i18n::tr(group).into(),
            said: names.iter().map(|name| i18n::tr(name)).collect::<Vec<_>>().join(" · ").into(),
        };
        store.set_game_notes(ModelRc::new(VecModel::from(looked.notes.iter().map(note).collect::<Vec<_>>())));
        *self.looked.lock().unwrap() = looked;
    }

    /// The same, in another language.
    pub(crate) fn show_looked_again(&self, ui: &AppWindow) {
        let looked = self.looked.lock().unwrap().clone();
        self.show_looked(ui, looked);
    }
}
