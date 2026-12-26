use super::*;

#[test]
fn marked_files_go_to_the_trash_after_asking() {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::MiMusica));
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
    s.update(Action::ToggleMark); // a, and moves to b
    s.update(Action::Down); // c
    s.update(Action::ToggleMark);
    assert_eq!(s.marked.len(), 2);
    assert!(s.status.starts_with("2 marcados"), "{}", s.status);
    s.update(Action::Trash);
    let marked = vec![PathBuf::from("/m/a.mp3"), PathBuf::from("/m/c.mp3")];
    assert_eq!(s.confirm, Some(Confirm::Trash(marked.clone())));
    assert!(s.key_context().confirm);
    assert_eq!(s.update(Action::Confirm(true)), [Effect::Trash(marked.clone())]);
    s.update(Action::Trashed(Ok(marked)));
    assert_eq!(s.listing().unwrap().items, Items::Files(files(&["b"]), MediaKind::Music));
    assert!(s.marked.is_empty());
    assert!(s.status.contains("2 a la papelera"), "{}", s.status);
    // Nothing marked: the selected file; saying no keeps it.
    s.update(Action::Trash);
    assert_eq!(s.confirm, Some(Confirm::Trash(vec![PathBuf::from("/m/b.mp3")])));
    assert!(s.update(Action::Confirm(false)).is_empty());
    s.update(Action::Trashed(Err("permiso denegado".into())));
    assert!(s.status.contains("permiso denegado"));
    assert_eq!(s.listing().unwrap().items.len(), 1);
}

fn music_list(names: &[&str]) -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::MiMusica));
    s.update(Action::Loaded(id, Ok(Items::Files(files(names), MediaKind::Music))));
    s
}

#[test]
fn slash_filters_a_file_list_as_i_type_and_esc_brings_it_back() {
    let mut s = music_list(&["Tema uno", "Otro", "tema dos"]);
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Filter));
    for c in "TEMA".chars() {
        s.update(Action::Input(c));
    }
    assert_eq!(s.listing().unwrap().items.len(), 2, "any case, live");
    s.update(Action::Backspace);
    s.update(Action::Backspace);
    assert_eq!(s.listing().unwrap().items.len(), 2, "'te' still matches both");
    s.update(Action::Input('x'));
    assert_eq!(s.listing().unwrap().items.len(), 0);
    s.update(Action::Backspace);
    s.update(Action::Enter);
    assert_eq!(s.prompt, None);
    assert_eq!(s.listing().unwrap().filter, "te", "Enter keeps it");
    s.update(Action::Back);
    assert_eq!(s.listing().unwrap().items.len(), 3, "the first Esc only lifts the filter");
    assert_eq!(s.stack.len(), 1);
    s.update(Action::FocusSearch);
    s.update(Action::Input('o'));
    s.update(Action::Back);
    assert_eq!(s.listing().unwrap().items.len(), 3, "Esc in the box clears it too");
}

#[test]
fn slash_still_searches_youtube_outside_file_lists() {
    let mut s = with_videos(&["a"]);
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Everything));
}

#[test]
fn moving_asks_for_a_folder_and_the_list_follows() {
    let mut s = music_list(&["a", "b", "c"]);
    s.update(Action::ToggleMark);
    s.update(Action::Down);
    s.update(Action::ToggleMark);
    s.update(Action::MoveFiles);
    let marked = vec![PathBuf::from("/m/a.mp3"), PathBuf::from("/m/c.mp3")];
    assert_eq!(s.prompt, Some(Prompt::Move(marked.clone())));
    assert_eq!(s.query, "/m", "starts at the folder they are in");
    s.query = "/otra".into();
    assert_eq!(s.update(Action::Enter), [Effect::MoveFiles { files: marked.clone(), dir: "/otra".into() }]);
    let moved = vec![(marked[0].clone(), PathBuf::from("/otra/a.mp3"))];
    s.update(Action::Relocated(Outcome { moved, error: Some("ya existe".into()) }));
    assert!(s.status.contains("ya existe"), "{}", s.status);
    let Items::Files(files, _) = &s.listing().unwrap().items else { panic!() };
    assert!(files.iter().any(|f| f.path == Path::new("/otra/a.mp3")));
    assert!(s.marked.contains(&PathBuf::from("/m/c.mp3")) && !s.marked.contains(&marked[0]));
}

#[test]
fn renaming_starts_from_the_current_name() {
    let mut s = music_list(&["a", "b"]);
    s.update(Action::Down);
    s.update(Action::Rename);
    assert_eq!(s.prompt, Some(Prompt::Rename(PathBuf::from("/m/b.mp3"))));
    assert_eq!(s.query, "b");
    s.update(Action::Input('2'));
    assert_eq!(
        s.update(Action::Enter),
        [Effect::RenameFile { from: PathBuf::from("/m/b.mp3"), name: "b2".into() }]
    );
    let moved = vec![(PathBuf::from("/m/b.mp3"), PathBuf::from("/m/b2.mp3"))];
    s.update(Action::Relocated(Outcome { moved, error: None }));
    let Items::Files(files, _) = &s.listing().unwrap().items else { panic!() };
    assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a", "b2"]);
    assert_eq!(s.listing().unwrap().selected, 1, "the selection stays on the renamed file");
}

#[test]
fn moving_and_renaming_need_a_file() {
    let mut s = with_videos(&["a"]);
    s.update(Action::MoveFiles);
    s.update(Action::Rename);
    assert_eq!(s.prompt, None);
}

#[test]
fn marking_does_nothing_outside_file_lists() {
    let mut s = with_videos(&["a"]);
    assert!(s.update(Action::ToggleMark).is_empty());
    s.update(Action::Trash);
    assert_eq!(s.confirm, None);
}

fn files(names: &[&str]) -> Vec<LocalFile> {
    names
        .iter()
        .map(|n| LocalFile {
            path: format!("/m/{n}.mp3").into(),
            name: n.to_string(),
            folder: "Disco".into(),
            size: 0,
        })
        .collect()
}

#[test]
fn local_sections_scan_their_kind() {
    let mut s = state();
    assert!(matches!(
        open(&mut s, Section::MisVideos).as_slice(),
        [Effect::ScanMedia { kind: MediaKind::Video, .. }]
    ));
    assert!(matches!(
        open(&mut s, Section::MiMusica).as_slice(),
        [Effect::ScanMedia { kind: MediaKind::Music, .. }]
    ));
}

#[test]
fn music_plays_from_the_chosen_song_to_the_end() {
    let mut s = state();
    let id = match open(&mut s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
    s.update(Action::Down);
    let playback = match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, playback)] => playback.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(playback.queue, ["/m/b.mp3", "/m/c.mp3"]);
    assert!(playback.audio_only);
    assert_eq!((playback.title.as_str(), playback.video), ("b", None));
    // The song plays behind the list: no tab to go to.
    assert_eq!(s.active, 0, "the list stays on screen");
    let tab = s.music.expect("the music tab");
    assert_eq!(s.update(Action::MusicNext), [Effect::Command(tab, PlayerCommand::NextTrack)]);
    assert_eq!(s.update(Action::MusicPrev), [Effect::Command(tab, PlayerCommand::PrevTrack)]);
    assert_eq!(s.update(Action::MusicPause), [Effect::Command(tab, PlayerCommand::TogglePause)]);
    assert_eq!(s.update(Action::MusicVolume(5)), [Effect::Command(tab, PlayerCommand::Volume(5))]);
    assert_eq!(s.update(Action::MusicSeek(30)), [Effect::Command(tab, PlayerCommand::SeekTo(30))]);
    // No YouTube video: watch later / subscribe do nothing.
    assert!(s.update(Action::ToggleLater).is_empty());
}

#[test]
fn music_says_once_that_there_is_no_login() {
    let mut s = state();
    let id = match open(&mut s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    let saved = s.update(Action::Loaded(id, Ok(Items::Files(files(&["a"]), MediaKind::Music))));
    assert!(s.status.contains("Ajustes"), "{}", s.status);
    assert!(matches!(saved.as_slice(), [Effect::SaveSetting { key: "music_hinted", .. }]));
    // The second time it stays quiet.
    let id = match open(&mut s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    let saved = s.update(Action::Loaded(id, Ok(Items::Files(files(&["a"]), MediaKind::Music))));
    assert!(saved.is_empty());
    assert!(!s.status.contains("Ajustes"), "{}", s.status);
}

#[test]
fn reload_asks_for_the_list_on_screen_again() {
    let mut s = state();
    assert!(s.update(Action::Reload).is_empty(), "nothing is open");
    let id = match open(&mut s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b"]), MediaKind::Music))));
    let again = match s.update(Action::Reload).as_slice() {
        [Effect::ScanMedia { id, kind: MediaKind::Music }] => *id,
        other => panic!("{other:?}"),
    };
    assert_ne!(again, id);
    s.update(Action::Loaded(again, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
    assert_eq!(s.stack.len(), 1, "it takes the place of the old one");
    assert!(matches!(&s.stack[0].items, Items::Files(f, _) if f.len() == 3));
    // Settings and the like have nothing to ask again.
    s.update(Action::OpenSection(Section::ALL.iter().position(|x| *x == Section::Configuracion).unwrap()));
    s.update(Action::Reload);
    assert!(s.status.contains("recarga") || s.status.contains("Recargando"), "{}", s.status);
}

#[test]
fn a_local_video_plays_alone() {
    let playback = Playback::local(&files(&["a", "b"]), 0, MediaKind::Video).unwrap();
    assert_eq!(playback.queue, ["/m/a.mp3"]);
    assert!(!playback.audio_only);
    assert!(Playback::local(&files(&["a"]), 5, MediaKind::Video).is_none());
}

#[test]
fn media_folders_are_edited_as_a_list() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::MusicDirs), "~/Música (del sistema)");
    assert!(change(&mut s, Setting::MusicDirs).is_empty());
    assert_eq!(s.prompt, Some(Prompt::MediaDirs(MediaKind::Music)));
    type_text(&mut s, "~/Música, /mnt/discos");
    let list = SettingValue::List(vec!["~/Música".into(), "/mnt/discos".into()]);
    assert_eq!(s.update(Action::Enter), [saved("media", "music_dirs", list)]);
    assert_eq!(s.setting_value(Setting::MusicDirs), "~/Música, /mnt/discos");
}

fn entry(id: &str, size: u64) -> crate::trashbin::Entry {
    crate::trashbin::Entry { id: id.into(), name: format!("{id}.mkv"), folder: "/home/x".into(), size, deleted: 0 }
}

fn open_trash(s: &mut State) {
    let id = match open(s, Section::Papelera).as_slice() {
        [Effect::ListTrash { id }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Trash(vec![entry("big", 5_000_000_000), entry("small", 10)]))));
}

#[test]
fn the_trash_puts_things_back_with_enter() {
    let mut s = state();
    open_trash(&mut s);
    assert_eq!(s.update(Action::Enter), [Effect::RestoreTrash(vec!["big".into()])]);
    s.update(Action::Down);
    assert_eq!(s.update(Action::Enter), [Effect::RestoreTrash(vec!["small".into()])]);
}

#[test]
fn deleting_for_good_asks_first_and_x_takes_the_selected_one() {
    let mut s = state();
    open_trash(&mut s);
    assert!(s.update(Action::Trash).is_empty());
    assert!(matches!(&s.confirm, Some(Confirm::PurgeTrash { ids, .. }) if ids == &["big".to_string()]));
    assert_eq!(s.update(Action::Confirm(true)), [Effect::PurgeTrash(vec!["big".into()])]);
    // "No" does nothing.
    s.update(Action::Trash);
    assert!(s.update(Action::Confirm(false)).is_empty());
}

#[test]
fn emptying_the_trash_asks_first_and_takes_everything() {
    let mut s = state();
    open_trash(&mut s);
    assert!(s.update(Action::EmptyTrash).is_empty());
    assert!(matches!(&s.confirm, Some(Confirm::PurgeTrash { ids, bytes, .. }) if ids.len() == 2 && *bytes == 5_000_000_010));
    assert_eq!(s.update(Action::Confirm(true)), [Effect::PurgeTrash(vec!["big".into(), "small".into()])]);
}

#[test]
fn after_a_change_the_trash_is_read_again() {
    let mut s = state();
    open_trash(&mut s);
    let effects = s.update(Action::TrashChanged(Ok("1 deleted".into())));
    assert!(matches!(effects.as_slice(), [Effect::ListTrash { .. }]), "{effects:?}");
    assert!(s.status.contains("1 deleted"));
    assert!(s.update(Action::TrashChanged(Err("busy".into()))).is_empty());
    assert!(s.status.contains("busy"));
}

#[test]
fn marked_things_in_the_trash_go_back_or_go_for_good_together() {
    let mut s = state();
    open_trash(&mut s);
    s.update(Action::ToggleMark); // big
    s.update(Action::ToggleMark); // small
    assert_eq!(s.update(Action::Enter), [Effect::RestoreTrash(vec!["big".into(), "small".into()])]);
    s.update(Action::Trash);
    assert!(matches!(&s.confirm, Some(Confirm::PurgeTrash { ids, .. }) if ids.len() == 2));
}

fn open_music(s: &mut State) {
    let id = match open(s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
}

#[test]
fn p_asks_for_a_playlist_and_adds_the_marked_songs() {
    let mut s = state();
    open_music(&mut s);
    s.update(Action::ToggleMark);
    s.update(Action::ToggleMark);
    s.update(Action::AddToList);
    assert!(matches!(&s.prompt, Some(Prompt::AddToList(f)) if f.len() == 2));
    for c in "Cena".chars() {
        s.update(Action::Input(c));
    }
    let effects = s.update(Action::Enter);
    assert!(matches!(effects.as_slice(), [Effect::AddToMusicList { name, files }] if name == "Cena" && files.len() == 2), "{effects:?}");
    s.update(Action::MusicListChanged(Ok("done".into())));
    assert!(s.marked.is_empty(), "the marks go once the songs are in the list");
}

#[test]
fn p_without_songs_says_what_to_do() {
    let mut s = state();
    s.update(Action::AddToList);
    assert!(s.prompt.is_none());
    assert!(s.status.contains("p:"), "{}", s.status);
}

#[test]
fn a_playlist_opens_in_its_own_order_and_x_takes_a_song_out_of_it() {
    let mut s = state();
    let id = match open(&mut s, Section::ListasMusica).as_slice() {
        [Effect::ListMusicLists { id }] => *id,
        other => panic!("{other:?}"),
    };
    let list = crate::domain::Playlist { id: "/p/Cena.m3u".into(), title: "Cena".into(), count: Some("2 canciones".into()), thumbnail: None };
    s.update(Action::Loaded(id, Ok(Items::Playlists(vec![list]))));
    let id = match s.update(Action::Enter).as_slice() {
        [Effect::ReadMusicList { id, path }] if path.ends_with("Cena.m3u") => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["z", "a"]), MediaKind::Music))));
    let names: Vec<_> = match &s.listing().unwrap().items {
        Items::Files(f, _) => f.iter().map(|f| f.name.clone()).collect(),
        other => panic!("{other:?}"),
    };
    assert_eq!(names, ["z", "a"], "the list's order, not sorted");
    let effects = s.update(Action::Trash);
    assert!(matches!(effects.as_slice(), [Effect::RemoveFromMusicList { file, .. }] if file.ends_with("z.mp3")), "{effects:?}");
    // From the list of lists, x asks before deleting one.
    s.update(Action::Back);
    s.update(Action::Trash);
    assert!(matches!(s.confirm, Some(Confirm::DeleteMusicList { .. })));
}

#[test]
fn a_new_song_replaces_the_one_playing_and_stop_closes_it() {
    let mut s = state();
    open_music_for_keys(&mut s);
    s.update(Action::Enter);
    let first = s.music.unwrap();
    s.update(Action::Down);
    let effects = s.update(Action::Enter);
    assert!(effects.contains(&Effect::Close(first)), "{effects:?}");
    assert_eq!(s.tabs.len(), 1, "one music tab at a time");
    let second = s.music.unwrap();
    assert_ne!(first, second);
    assert_eq!(s.update(Action::MusicStop), [Effect::Close(second)]);
    assert!(s.music.is_none() && s.tabs.is_empty() && !s.music_panel());
}

fn open_music_for_keys(s: &mut State) {
    let id = match open(s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b"]), MediaKind::Music))));
}

#[test]
fn p_offers_the_playlists_there_are_and_arrows_or_tab_pick_one() {
    let mut s = state();
    open_music(&mut s);
    let effects = s.update(Action::AddToList);
    assert_eq!(effects, [Effect::MusicListNames], "it asks which lists there are");
    s.update(Action::MusicListNames(vec![("Cena".into(), 3), ("Correr".into(), 5), ("Fiesta".into(), 1)]));
    // Down takes the first, then the next; Up goes back; Tab goes forward and round.
    s.update(Action::PromptStep(1));
    assert_eq!(s.query, "Cena");
    s.update(Action::PromptStep(1));
    assert_eq!(s.query, "Correr");
    s.update(Action::PromptStep(-1));
    assert_eq!(s.query, "Cena");
    s.update(Action::PromptStep(-1));
    assert_eq!(s.query, "Fiesta", "round the end");
    s.update(Action::CycleScope);
    assert_eq!(s.query, "Cena");
    // Enter adds to the one chosen.
    let effects = s.update(Action::Enter);
    assert!(matches!(effects.as_slice(), [Effect::AddToMusicList { name, .. }] if name == "Cena"), "{effects:?}");
}

#[test]
fn a_new_name_is_still_a_new_list_and_up_starts_from_the_last() {
    let mut s = state();
    open_music(&mut s);
    s.update(Action::AddToList);
    s.update(Action::MusicListNames(vec![("Cena".into(), 3), ("Correr".into(), 5)]));
    s.update(Action::PromptStep(-1));
    assert_eq!(s.query, "Correr", "up from nothing is the last one");
    for _ in 0.."Correr".len() {
        s.update(Action::Backspace);
    }
    for c in "Nueva".chars() {
        s.update(Action::Input(c));
    }
    let effects = s.update(Action::Enter);
    assert!(matches!(effects.as_slice(), [Effect::AddToMusicList { name, .. }] if name == "Nueva"), "{effects:?}");
}

#[test]
fn the_tab_of_the_song_playing_goes_to_my_music_with_its_player() {
    let mut s = state();
    open_music_for_keys(&mut s);
    s.update(Action::Enter);
    assert!(s.music.is_some());
    // Wandering off to another section: the song's tab brings the music list back.
    s.update(Action::OpenSection(Section::Historial.index()));
    assert!(!matches!(s.listing().map(|l| &l.items), Some(Items::Files(_, MediaKind::Music))));
    let effects = s.update(Action::GoTab(1));
    assert_eq!(s.active, 0, "not an empty tab");
    assert!(matches!(effects.as_slice(), [Effect::ScanMedia { .. }]), "{effects:?}");
}

fn amule_download(name: &str, paused: bool) -> crate::amule::Download {
    crate::amule::Download {
        hash: Some([name.len() as u8; 16]),
        name: name.into(),
        size: 1000,
        done: 100,
        speed: 0,
        status: if paused { crate::amule::DownloadStatus::Paused } else { crate::amule::DownloadStatus::Ready },
        paused,
        sources: 3,
        sources_transferring: 0,
        priority: 12,
        ed2k_link: None,
    }
}

fn amule_open(s: &mut State, downloads: Vec<crate::amule::Download>) {
    let id = match open(s, Section::P2pDownloads).as_slice() {
        [Effect::ListAmule { id }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Amule(downloads))));
}

#[test]
fn enter_in_the_amule_list_pauses_a_running_download_and_resumes_a_paused_one() {
    let mut s = state();
    amule_open(&mut s, vec![amule_download("aa", false), amule_download("bbb", true)]);
    let effects = s.update(Action::Enter);
    assert_eq!(effects, vec![Effect::AmuleDo { op: crate::amule::Op::Pause, hashes: vec![[2; 16]] }]);
    s.update(Action::Down);
    let effects = s.update(Action::Enter);
    assert_eq!(effects, vec![Effect::AmuleDo { op: crate::amule::Op::Resume, hashes: vec![[3; 16]] }]);
}

#[test]
fn x_in_the_amule_list_asks_before_cancelling_and_y_cancels() {
    let mut s = state();
    amule_open(&mut s, vec![amule_download("aa", false)]);
    assert!(s.update(Action::Trash).is_empty());
    assert!(matches!(s.confirm, Some(Confirm::CancelAmule { .. })));
    let effects = s.update(Action::Confirm(true));
    assert_eq!(effects, vec![Effect::AmuleDo { op: crate::amule::Op::Cancel, hashes: vec![[2; 16]] }]);
}

#[test]
fn the_amule_list_keeps_its_place_when_the_queue_is_read_again() {
    let mut s = state();
    amule_open(&mut s, vec![amule_download("aa", false), amule_download("bbb", false), amule_download("cccc", false)]);
    s.update(Action::Down);
    s.update(Action::Down);
    assert!(s.amule_on_screen());
    // A pause was done: the queue is read quietly and the cursor stays.
    assert_eq!(s.update(Action::AmuleChanged(Ok("done".into()))), vec![Effect::PollAmule]);
    s.update(Action::AmulePolled(Ok(vec![amule_download("aa", false), amule_download("bbb", true)])));
    assert_eq!(s.listing().unwrap().selected, 1, "the list got shorter: the cursor stays on the last one");
    // n asks for a link, and Enter hands it over.
    s.update(Action::AddEd2kLink);
    assert!(matches!(s.prompt, Some(Prompt::AmuleLink)));
}

#[test]
fn each_search_gets_its_own_little_tab_and_the_ones_before_stay() {
    use crate::amule::SearchResult;
    let mut s = state();
    amule_open(&mut s, vec![amule_download("aa", false)]);
    s.update(Action::SubTab(1));
    s.update(Action::SubTab(1));
    let found = |name: &str| SearchResult { hash: [1; 16], name: name.into(), size: 1, sources: 1, complete_sources: 0, known: false };
    let mut look_for = |s: &mut State, text: &str, name: &str| {
        s.update(Action::FocusSearch);
        assert!(s.query.is_empty(), "a search starts from an empty box");
        s.query = text.into();
        s.update(Action::Enter);
        s.update(Action::AmuleSearched(Ok(vec![found(name)])));
    };
    look_for(&mut s, "a", "a.iso");
    assert_eq!(s.amule_tabs.len(), 1, "the first search uses the empty tab");
    look_for(&mut s, "b", "b.iso");
    assert_eq!(s.amule_tabs.len(), 2, "the second one opens its own");
    let names = |s: &State| match &s.stack.last().unwrap().items {
        Items::AmuleSearch(f) => f.iter().map(|r| r.name.clone()).collect::<Vec<_>>(),
        _ => panic!(),
    };
    assert_eq!(names(&s), ["b.iso"]);
    s.update(Action::AmuleSearchTab(-1));
    assert_eq!((names(&s), s.amule_query.as_str()), (vec!["a.iso".to_owned()], "a"), "[ goes back to the first, with its results");
    s.update(Action::AmuleSearchTab(1));
    assert_eq!(names(&s), ["b.iso"]);
    s.update(Action::Trash);
    assert_eq!((s.amule_tabs.len(), names(&s)), (1, vec!["a.iso".to_owned()]), "x closes the one on screen");
}

#[test]
fn the_arrows_go_round_the_pages_of_amule_and_each_page_does_its_own_thing() {
    use crate::amule::{Overview, SearchKind, SearchResult};
    let mut s = state();
    amule_open(&mut s, vec![amule_download("aa", false)]);
    assert_eq!(s.amule_tab(), Some(AmuleTab::Downloads));
    // → what finished: the files of the folder, and Enter plays or locates the one chosen.
    let id = match s.update(Action::SubTab(1)).as_slice() {
        [Effect::ListAmuleDone { id }] => *id,
        other => panic!("{other:?}"),
    };
    let file = |name: &str| LocalFile { path: format!("/p2p/{name}").into(), name: name.into(), folder: String::new(), size: 5 };
    s.update(Action::Loaded(id, Ok(Items::AmuleDone(vec![file("cap1.iso")]))));
    assert_eq!(s.amule_tab(), Some(AmuleTab::Done));
    assert!(s.update(Action::Enter).is_empty(), "what is not video or music is only located");
    assert!(s.status.contains("/p2p/cap1.iso"), "{}", s.status);
    // x asks, and sends it to the trash (where it is put back or deleted for good).
    s.update(Action::Trash);
    assert!(matches!(&s.confirm, Some(Confirm::Trash(paths)) if paths == &[std::path::PathBuf::from("/p2p/cap1.iso")]));
    s.confirm = None;
    // → the search page, empty until something is looked for.
    s.update(Action::SubTab(1));
    assert_eq!(s.amule_tab(), Some(AmuleTab::Search));
    s.update(Action::FocusSearch);
    assert!(matches!(s.prompt, Some(Prompt::AmuleSearch)), "/ asks what to look for here");
    s.query = "ubuntu".into();
    let effects = s.update(Action::Enter);
    assert_eq!(effects, vec![Effect::AmuleSearch { text: "ubuntu".into(), kind: SearchKind::Global }]);
    // t changes where to look.
    s.update(Action::ToggleHomeAll);
    assert_eq!(s.amule_kind, SearchKind::Local);
    let found = |known| SearchResult { hash: [7; 16], name: "x.iso".into(), size: 10, sources: 3, complete_sources: 1, known };
    s.update(Action::AmuleSearched(Ok(vec![found(false)])));
    s.update(Action::CycleSort);
    assert_eq!(s.amule_sort, crate::amule::ResultSort::Size, "o goes round the orders");
    assert_eq!(s.update(Action::Enter), vec![Effect::AmuleGet([7; 16])], "Enter downloads what is selected");
    s.update(Action::AmuleSearched(Ok(vec![found(true)])));
    assert!(s.update(Action::Enter).is_empty(), "one aMule already has is not asked for twice");
    // → the servers page lists them, and R downloads the list again.
    let id = match s.update(Action::SubTab(1)).as_slice() {
        [Effect::ListAmuleServers { id }] => *id,
        other => panic!("{other:?}"),
    };
    let server = crate::amule::Server { ip: [1, 2, 3, 4], port: 4661, name: "srv".into(), ..Default::default() };
    s.update(Action::Loaded(id, Ok(Items::AmuleServers(vec![server.clone()], None))));
    assert_eq!(s.amule_tab(), Some(AmuleTab::Servers));
    assert_eq!(s.update(Action::Enter), vec![Effect::AmuleServerOp(crate::amule::ServerOp::Connect(server.clone()))]);
    assert_eq!(s.update(Action::Trash), vec![Effect::AmuleServerOp(crate::amule::ServerOp::Remove(server))]);
    assert_eq!(s.update(Action::UpdateAmuleServers), vec![Effect::AmuleServerOp(crate::amule::ServerOp::Update)]);
    s.update(Action::AddEd2kLink);
    assert!(matches!(s.prompt, Some(Prompt::AmuleServer)), "n asks for a server's ip:port here");
    s.prompt = None;
    // → the settings page reads aMule.
    assert_eq!(s.update(Action::SubTab(1)), vec![Effect::AmuleOverview]);
    assert_eq!(s.amule_tab(), Some(AmuleTab::Settings));
    let overview = Overview { status: Default::default(), dirs: crate::amule::Directories { incoming: "/in".into(), temp: "/tmp".into() } };
    s.update(Action::AmuleOverview(Ok(overview)));
    for _ in 0..3 {
        s.update(Action::Down);
    }
    s.update(Action::Enter);
    assert!(matches!(s.prompt, Some(Prompt::AmuleIncoming)), "the 4th row changes the download folder");
    assert_eq!(s.query, "/in", "with what aMule has now");
    s.query = "/data/in".into();
    let effects = s.update(Action::Enter);
    assert_eq!(s.config.amule.incoming_dir, "/data/in");
    assert!(effects.contains(&Effect::AmuleFolders));
    // ← goes round to the downloads again.
    assert!(matches!(s.update(Action::SubTab(1)).as_slice(), [Effect::ListAmule { .. }]));
    assert_eq!(Section::P2pSearch.hub(), Some(Hub::P2p), "P2P has its own entry in the menu");
}

#[test]
fn enter_on_a_finished_download_plays_it_here_and_anything_else_is_only_located() {
    let mut s = state();
    let mut done = amule_download("film.mkv", false);
    done.status = crate::amule::DownloadStatus::Complete;
    amule_open(&mut s, vec![done]);
    assert_eq!(s.update(Action::Enter), vec![Effect::AmulePlay("film.mkv".into())], "finished: plays, does not pause");
    // A file that is neither video nor music is not played.
    assert!(s.update(Action::AmuleFile(Ok("/in/readme.pdf".into()))).is_empty());
    assert!(s.status.contains("/in/readme.pdf"), "{}", s.status);
    // A missing file says why.
    assert!(s.update(Action::AmuleFile(Err("gone".into()))).is_empty());
    assert!(s.status.contains("gone"));
}

#[test]
fn the_guide_for_amule_does_its_step_on_enter_and_gives_way_when_aml_answers() {
    let mut s = state();
    amule_open(&mut s, Vec::new());
    assert!(!s.amule_guide_showing(), "no guide while nothing is wrong");
    s.update(Action::AmuleHelp(vec!["⚠ aMule off".into(), "      some command".into()]));
    assert!(s.amule_guide_showing());
    assert_eq!(s.update(Action::Enter), vec![Effect::AmuleSetup], "Enter does the step of the guide");
    // Y copies the command it shows.
    assert_eq!(s.update(Action::CopyLink), vec![Effect::CopyText("some command".into())]);
    // A failed read in the background does not bury what the guide says.
    s.status = "guide".into();
    s.update(Action::AmulePolled(Err("refused".into())));
    assert_eq!(s.status, "guide");
    // Once aMule answers, the list takes its place.
    s.update(Action::AmulePolled(Ok(vec![amule_download("aa", false)])));
    assert!(!s.amule_guide_showing() && s.amule_help.is_empty());
}
