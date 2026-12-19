use super::*;

#[test]
fn the_download_menu_picks_the_quality() {
    let mut s = with_videos(&["a"]);
    s.update(Action::DownloadAs);
    assert!(matches!(s.confirm, Some(Confirm::DownloadAs(_))));
    let effects = s.update(Action::Choose(5));
    assert_eq!(effects, [Effect::Download { id: 0, video: video("a"), clip: None, quality: Some(DownloadQuality::Up(720)) }]);
    assert!(s.confirm.is_none());
    s.update(Action::DownloadAs);
    assert!(s.update(Action::Choose(10)).is_empty(), "no such choice");
    assert!(s.confirm.is_none());
    s.update(Action::DownloadAs);
    assert!(s.update(Action::Confirm(false)).is_empty());
    assert!(s.confirm.is_none(), "another key cancels");
    let mut s = with_videos(&["a"]);
    s.update(Action::DownloadAs);
    match s.update(Action::Choose(9)).as_slice() {
        [Effect::Download { quality: Some(DownloadQuality::Audio), .. }] => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn downloads_show_progress_finish_and_can_be_cancelled() {
    let mut s = with_videos(&["a", "b"]);
    assert_eq!(s.update(Action::Download), [Effect::Download { id: 0, video: video("a"), clip: None, quality: None }]);
    assert!(s.update(Action::Download).is_empty(), "already downloading");
    s.stack.last_mut().unwrap().selected = 1;
    assert_eq!(s.update(Action::Download), [Effect::Download { id: 1, video: video("b"), clip: None, quality: None }]);
    assert_eq!(s.downloading(), 2);
    open(&mut s, Section::Descargas);
    assert_eq!(s.listing().unwrap().kind, ListKind::Downloads);
    s.update(Action::DownloadProgress { id: 0, permille: 453, speed: "1MiB/s".into(), eta: "00:09".into() });
    let shown = |s: &State| match &s.listing().unwrap().items {
        Items::Downloads(d) => d.clone(),
        other => panic!("{other:?}"),
    };
    assert!(matches!(shown(&s)[1].state, DownloadState::Running { permille: 453, .. }), "newest first");
    // Cancel the selected one (b, the newest).
    assert_eq!(s.update(Action::Trash), [Effect::CancelDownload(1)]);
    assert!(s.update(Action::Downloaded { id: 1, result: Err("killed".into()) }).is_empty(), "stays cancelled");
    assert_eq!(shown(&s)[0].state, DownloadState::Cancelled);
    let file = PathBuf::from("/v/title a.mp4");
    let effects = s.update(Action::Downloaded { id: 0, result: Ok(file.clone()) });
    assert!(matches!(effects.as_slice(), [Effect::SaveDownloads(_)]));
    assert!(s.status.contains("/v"), "{}", s.status);
    s.listing_mut().selected = 1;
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, p)] => assert_eq!(p.queue, ["/v/title a.mp4"]),
        other => panic!("{other:?}"),
    }
    s.update(Action::GoTab(0));
    assert!(matches!(s.update(Action::Trash).as_slice(), [Effect::SaveDownloads(d)] if d.len() == 1));
    assert_eq!(s.downloading(), 0);
}

#[test]
fn quitting_with_downloads_running_asks_first() {
    let mut s = with_videos(&["a"]);
    s.update(Action::Download);
    s.update(Action::Quit);
    assert_eq!((s.quit, s.confirm.clone()), (false, Some(Confirm::Quit(1))));
    s.update(Action::Confirm(false));
    assert!(!s.quit);
    open(&mut s, Section::Salir);
    assert_eq!(s.confirm, Some(Confirm::Quit(1)), "the menu entry asks too");
    s.update(Action::Confirm(true));
    assert!(s.quit);
}

#[test]
fn x_marks_a_clip_and_the_second_mark_downloads_that_part() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let id = play(&mut s, 0);
    assert_eq!(s.update(Action::ClipMark), [Effect::ClipPoint(id)]);
    assert!(s.update(Action::ClipPoint(id, Some(83))).is_empty());
    assert_eq!(s.active_tab().unwrap().clip_start, Some(83));
    assert!(s.update(Action::ClipPoint(id, Some(60))).is_empty(), "the end must come after the start");
    assert_eq!(s.active_tab().unwrap().clip_start, None, "and marking starts over");
    s.update(Action::ClipPoint(id, Some(83)));
    match s.update(Action::ClipPoint(id, Some(125))).as_slice() {
        [Effect::Download { video, clip: Some((83, 125)), .. }] => assert!(video.title.contains("✂"), "{}", video.title),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.downloads.len(), 1);
    assert_eq!(s.update(Action::CopyLink), [Effect::CopyLink(id)]);
}

#[test]
fn a_finished_download_can_be_renamed_and_the_list_remembers() {
    let mut s = state();
    let video = crate::domain::video("a");
    s.downloads.push(Download { id: 1, video, state: DownloadState::Done("/d/a.mp4".into()) });
    s.update(Action::OpenSection(Section::ALL.iter().position(|x| *x == Section::Descargas).unwrap()));
    s.update(Action::Rename);
    assert_eq!(s.prompt, Some(Prompt::Rename(PathBuf::from("/d/a.mp4"))));
    let moved = vec![(PathBuf::from("/d/a.mp4"), PathBuf::from("/d/nuevo.mp4"))];
    let effects = s.update(Action::Relocated(Outcome { moved, error: None }));
    assert!(matches!(effects.as_slice(), [Effect::SaveDownloads(d)]
        if d[0].state == DownloadState::Done("/d/nuevo.mp4".into())));
}

#[test]
fn download_selected_video() {
    let mut s = with_videos(&["a"]);
    assert_eq!(s.update(Action::Download), vec![Effect::Download { id: 0, video: video("a"), clip: None, quality: None }]);
    s.focus = Focus::Menu;
    assert!(s.update(Action::Download).is_empty());
}

#[test]
fn the_selected_video_is_weighed_once() {
    let mut s = with_videos(&["a", "b"]);
    s.update(Action::GoTab(0));
    assert_eq!(s.size_wanted().unwrap().id, "a");
    s.update(Action::Sized("a".into(), Ok(Size { bytes: Some(1), ..Size::default() })));
    assert!(s.size_wanted().is_none(), "known");
    s.update(Action::Down);
    assert_eq!(s.size_wanted().unwrap().id, "b");
    s.update(Action::Sized("b".into(), Err("falló".into())));
    assert!(s.size_wanted().is_none(), "failed: not asked again");
}

#[test]
fn download_dir_is_edited_in_place() {
    let mut s = state();
    assert!(change(&mut s, Setting::DownloadDir).is_empty());
    assert_eq!(s.prompt, Some(Prompt::DownloadDir));
    type_text(&mut s, "~/Descargas");
    assert_eq!(s.update(Action::Enter), [saved("download", "dir", text("~/Descargas"))]);
    assert_eq!(s.config.download.dir, "~/Descargas");
}

#[test]
fn the_download_menu_offers_only_what_the_video_has() {
    let mut s = with_videos(&["a"]);
    assert_eq!(s.update(Action::DownloadAs), [Effect::OriginalHeight(video("a"))], "asks how high it goes");
    // Not known yet: every choice.
    assert_eq!(s.download_menu("a").len(), DownloadQuality::ALL.len());
    s.update(Action::Original("a".into(), Ok(720)));
    let menu = s.download_menu("a");
    assert_eq!(
        menu,
        [
            DownloadQuality::Up(9999),
            DownloadQuality::Up(720),
            DownloadQuality::Up(480),
            DownloadQuality::Up(360),
            DownloadQuality::Up(240),
            DownloadQuality::Audio
        ]
    );
    // The numbers follow what is shown: 2 is now 720p.
    let effects = s.update(Action::Choose(2));
    assert!(matches!(effects.as_slice(), [Effect::Download { quality: Some(DownloadQuality::Up(720)), .. }]));
    // Known: not asked again.
    assert!(s.update(Action::DownloadAs).is_empty());
    // A failed lookup leaves the full menu.
    let mut s = with_videos(&["b"]);
    s.update(Action::Original("b".into(), Err("x".into())));
    assert_eq!(s.download_menu("b").len(), DownloadQuality::ALL.len());
}
