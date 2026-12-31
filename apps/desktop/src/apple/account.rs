//! Native account library. Only the Apple-authorized grant is handed to this service.
//! Fixture mode never opens the Windows credential store.
mod catalog;
use super::*;
use echovault_apple_music::library::{
    Credentials, Cursor, Failure as ApiError, Item as Resource, List, Section, Session,
};

#[derive(Default)]
pub(super) struct Library {
    pub(super) shown: bool,
    session: Option<Session>,
    search: catalog::Search,
    shelves: Vec<Loaded>,
    title: Option<String>,
    list: Option<List>,
    items: Vec<Resource>,
    visible: usize,
    syncing: bool,
    next: Option<Cursor>,
    error: Option<Issue>,
    epoch: u64,
    job: Option<Task<()>>,
}
struct Loaded {
    list: List,
    title: Option<String>,
    items: Vec<Resource>,
    visible: usize,
    next: Option<Cursor>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Issue {
    Developer,
    Login,
    Offline,
    Limit,
    Service,
    Storage,
    Preview,
    Runtime,
    WebView,
    Remember,
}

#[cfg(windows)]
fn credential(user: bool) -> Result<keyring::Entry, Issue> {
    let (target, account) = if user {
        ("EchoVault.MusicKit.User", "listener")
    } else {
        ("EchoVault.MusicKit.Developer", "developer")
    };
    keyring::Entry::new_with_target(target, "EchoVault", account).map_err(|_| Issue::Storage)
}
#[cfg(windows)]
fn read(user: bool) -> Result<Option<String>, Issue> {
    match credential(user)?.get_password() {
        Ok(s) => Ok(Some(s)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(Issue::Storage),
    }
}
#[cfg(not(windows))]
fn read(_: bool) -> Result<Option<String>, Issue> {
    Err(Issue::Runtime)
}
#[cfg(windows)]
fn remember(value: Option<&str>) -> Result<(), Issue> {
    let handle = credential(true)?;
    if let Some(value) = value {
        return handle.set_password(value).map_err(|_| Issue::Remember);
    }
    match handle.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(Issue::Storage),
    }
}
#[cfg(not(windows))]
fn remember(_: Option<&str>) -> Result<(), Issue> {
    Err(Issue::Runtime)
}
fn developer() -> Result<String, Issue> {
    read(false)?
        .filter(|v| Credentials::developer_valid(v))
        .ok_or(Issue::Developer)
}
impl Library {
    fn cancel(&mut self) {
        self.syncing = false;
        self.epoch += 1;
        self.job.take();
    }
    fn reset(&mut self) {
        self.cancel();
        self.items.clear();
        self.next = None;
        self.session = None;
        self.title = None;
        self.shelves.clear();
        self.search = Default::default();
        self.list = None;
        self.error = None;
    }
    fn select(&mut self, list: List, title: Option<String>) -> bool {
        self.cancel();
        self.error = None;
        if let Some(old) = self.list.take()
            && old != list
            && !self.items.is_empty()
        {
            self.shelves.push(Loaded {
                list: old,
                title: self.title.take(),
                items: std::mem::take(&mut self.items),
                visible: self.visible,
                next: self.next.take(),
            });
            if self.shelves.len() > 6 {
                self.shelves.remove(0);
            }
        }
        if let Some(i) = self.shelves.iter().position(|entry| entry.list == list) {
            let loaded = self.shelves.remove(i);
            self.items = loaded.items;
            self.next = loaded.next;
            self.visible = loaded.visible;
            self.title = loaded.title;
            self.list = Some(list);
            return false;
        }
        self.items.clear();
        self.visible = 50;
        self.next = Some(list.first());
        self.list = Some(list);
        self.title = title;
        true
    }
    fn failed(&mut self, err: ApiError) {
        self.error = Some(match err {
            ApiError::Developer => {
                self.reset();
                Issue::Developer
            }
            ApiError::Authorization => {
                self.reset();
                Issue::Login
            }
            ApiError::RateLimited => Issue::Limit,
            ApiError::Offline => Issue::Offline,
            _ => Issue::Service,
        });
    }
}
impl Shell {
    pub fn apple_connection_label(&self) -> &'static str {
        let library = &self.apple.library;
        if library.session.is_some() {
            self.tr("Connected", "接続済み")
        } else if library.job.is_some() {
            self.tr("Connecting…", "接続中…")
        } else {
            self.tr("Not connected", "未接続")
        }
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.apple.web = None;
        self.apple.parked = None;
        self.apple.library.reset();
        if !self.player.fixture {
            self.apple.library.error = remember(None).err();
        }
        cx.notify();
    }

    pub(super) fn start_web_login(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.apple.library.shown = true;
        self.apple.saved = false;
        self.apple.status = None;
        self.apple.library.error = None;
        self.apple.web = self.apple.parked.take().or_else(|| {
            let path = self.player.index_path();
            apple_web::SignIn::web_login(w, path.parent()?)
        });
        if self.apple.web.is_none() {
            self.apple.library.error = Some(Issue::WebView);
        }
        cx.notify();
    }

    fn start_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.apple.library.shown = true;
        self.apple.saved = false;
        let start = || -> Result<(String, Option<String>), Issue> {
            if self.player.fixture {
                return Err(Issue::Preview);
            }
            Ok((developer()?, read(true)?))
        };
        match start() {
            Ok((app, Some(user))) => self.verify_library(app, user, false, cx),
            Ok((app, None)) => {
                self.apple.library.error = None;
                self.apple.web = self
                    .player
                    .index_path()
                    .parent()
                    .and_then(|root| apple_web::SignIn::open(w, root, Some(app)));
                if self.apple.web.is_none() {
                    self.apple.library.error = Some(Issue::Runtime);
                }
                self.apple.status = None;
            }
            Err(error) => self.apple.library.error = Some(error),
        }
        cx.notify();
    }

    pub(super) fn accept_grant(&mut self, grant: String, cx: &mut Context<Self>) {
        self.apple.web = None;
        if self.player.fixture {
            return;
        }
        match developer() {
            Ok(app) => self.verify_library(app, grant, true, cx),
            Err(problem) => self.apple.library.error = Some(problem),
        }
        cx.notify();
    }

    fn verify_library(&mut self, app: String, user: String, persist: bool, cx: &mut Context<Self>) {
        let state = &mut self.apple.library;
        state.reset();
        let epoch = state.epoch;
        state.job = Some(cx.spawn(async move |this, cx| {
            let save = persist.then(|| user.clone());
            let result = cx
                .background_executor()
                .spawn(async move { Credentials::new(app, user)?.verify() })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                let state = &mut s.apple.library;
                if state.epoch != epoch {
                    return;
                }
                state.job.take();
                match result {
                    Ok(session) => {
                        state.session = Some(session);
                        let store_error = save.as_deref().and_then(|v| remember(Some(v)).err());
                        s.open_shelf(List::new(Section::Songs), cx);
                        s.apple.library.error = store_error;
                    }
                    Err(problem) => {
                        state.failed(problem);
                        if problem == ApiError::Authorization && remember(None).is_err() {
                            state.error = Some(Issue::Storage);
                        }
                    }
                }
                cx.notify();
            });
        }));
    }

    fn open_shelf(&mut self, list: List, cx: &mut Context<Self>) {
        self.open_apple_list(list, None, cx);
    }
    fn open_apple_list(&mut self, list: List, title: Option<String>, cx: &mut Context<Self>) {
        if self.apple.library.select(list, title) {
            self.load_more(cx);
        }
        cx.notify();
    }
    fn load_more(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.apple.library;
        let (Some(session), Some(cursor), None) = (
            state.session.clone(),
            state.next.clone(),
            state.job.as_ref(),
        ) else {
            return;
        };
        let epoch = state.epoch;
        state.error = None;
        state.job = Some(cx.spawn(async move |this, cx| {
            let mut next = Some(cursor);
            while let Some(cursor) = next.take() {
                let client = session.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { client.fetch(&cursor) })
                    .await;
                apple_web::wait_for_window(cx).await;
                let _ = this.update(cx, |s, cx| {
                    let state = &mut s.apple.library;
                    if state.epoch != epoch {
                        return;
                    }
                    match result {
                        Ok(page) => {
                            state.items.extend(page.items);
                            state.next = page.next;
                            if state.syncing && state.items.len() < 100_000 {
                                next = state.next.clone();
                            }
                        }
                        Err(problem) => {
                            state.failed(problem);
                            if problem == ApiError::Authorization && remember(None).is_err() {
                                state.error = Some(Issue::Storage);
                            }
                        }
                    }
                    if next.is_none() {
                        state.syncing = false;
                        state.job.take();
                    }
                    cx.notify();
                });
                if next.is_some() {
                    cx.background_executor()
                        .timer(Duration::from_millis(125))
                        .await;
                    apple_web::wait_for_window(cx).await;
                    if !this
                        .update(cx, |s, _| s.apple.library.epoch == epoch)
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            }
        }));
        cx.notify();
    }
    pub fn sign_in_button(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.apple.library;
        let connected = state.session.is_some();
        let pending = !connected && state.job.is_some();
        let label = if connected {
            self.tr("Sign out", "サインアウト")
        } else if pending {
            self.tr("Cancel", "キャンセル")
        } else if self.apple.parked.is_some() {
            self.tr("Resume sign-in", "サインインに戻る")
        } else {
            self.tr("Web sign-in", "Web サインイン")
        };
        row()
            .gap_2()
            .when(!connected && !pending && !self.player.fixture, |buttons| {
                buttons.child(
                    row()
                        .id("apple-library-connect")
                        .cursor_pointer()
                        .px_3()
                        .py_2()
                        .rounded_full()
                        .bg(self.color(4))
                        .text_color(self.color(0))
                        .child(self.tr("Connect library", "ライブラリに接続"))
                        .on_click(cx.listener(|s, _, w, cx| s.start_account(w, cx))),
                )
            })
            .child(
                row()
                    .id("apple-signin")
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_full()
                    .bg(self.color(2))
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if pending {
                            s.apple.library.reset();
                            cx.notify();
                        } else if connected {
                            s.disconnect(cx);
                        } else {
                            s.start_web_login(w, cx);
                        }
                    })),
            )
    }

    pub(super) fn account_page(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.apple.library;
        let mut page = col()
            .gap_4()
            .child(self.heading("Apple Music", 40.))
            .child(self.apple_nav(cx));
        if self.apple.parked.is_some() {
            page = page.child(
                row()
                    .items_center()
                    .gap_3()
                    .child(self.note(self.tr(
                        "Private Apple web session open",
                        "Apple のプライベートセッションを開いています",
                    )))
                    .child(
                        row()
                            .id("end-apple-session")
                            .cursor_pointer()
                            .px_3()
                            .py_2()
                            .rounded_full()
                            .bg(self.color(2))
                            .child(self.tr("Close web session", "セッションを閉じる"))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.apple.parked = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        if state.session.is_none() && state.job.is_none() {
            page = page.child(self.note(self.tr(
                "Web sign-in stays with Apple. Native library access needs separate MusicKit authorization.",
                "Web サインインとは別にライブラリへのアクセスには MusicKit 認証が必要です。"
            )));
        }
        if let Some(error) = state.error {
            let text=match error{
                Issue::Developer=>self.tr("EchoVault needs app authorization from Apple to read your library. Web sign-in alone cannot connect it.","ライブラリの読み込みにはアプリの認証が必要です。Web サインインのみでは接続できません。"),
                Issue::Login=>self.tr("Apple declined access. Check your subscription and sign in again.","アクセスが拒否されました。契約を確認して再度サインインしてください。"),
                Issue::Offline=>self.tr("Apple Music is offline. Try again shortly.","Apple Music に接続できません。"),
                Issue::Limit=>self.tr("Apple Music is rate limiting requests. Try again later.","時間をおいてから再試行してください。"),
                Issue::Storage=>self.tr("Windows Credential Manager was unavailable. Check the EchoVault.MusicKit.User entry before reconnecting.","Windows 資格情報マネージャーを確認してください。"),
                Issue::Remember=>self.tr("This session could not be saved. Sign in again after closing the app.","セッションを保存できませんでした。"),
                Issue::Preview=>self.tr("This disposable preview does not use saved credentials. Launch EchoVault normally to connect.","プレビューでは資格情報を使用しません。通常起動してください。"),
                Issue::WebView=>self.tr("Apple sign-in requires Microsoft Edge WebView2 on Windows.","Apple サインインには Windows の WebView2 が必要です。"),
                Issue::Runtime=>self.tr("This build requires the Windows MusicKit adapter and WebView2.","Windows MusicKit アダプターと WebView2 が必要です。"),
                Issue::Service=>self.tr("Could not load this library. Try again.","ライブラリを読み込めません。"),
            };
            page = page.child(div().text_color(self.color(5)).child(text));
        }
        let Some(session) = &state.session else {
            if state.error.is_some() || state.job.is_none() {
                return page;
            }
            return page
                .child(self.note(self.tr("Verifying access with Apple…", "アクセスを確認中…")));
        };
        let mut bar = row().flex_wrap().gap_2();
        for (id, title, section) in [
            ("my-songs", self.tr("Songs", "曲"), Section::Songs),
            ("my-albums", self.tr("Albums", "アルバム"), Section::Albums),
            (
                "my-artists",
                self.tr("Artists", "アーティスト"),
                Section::Artists,
            ),
            (
                "my-playlists",
                self.tr("Playlists", "プレイリスト"),
                Section::Playlists,
            ),
        ] {
            let selected = state.list.as_ref() == Some(&List::new(section));
            bar = bar.child(
                row()
                    .id(id)
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_full()
                    .when(selected, |d| d.bg(self.color(2)))
                    .child(title)
                    .on_click(cx.listener(move |s, _, _, cx| s.open_shelf(List::new(section), cx))),
            );
        }
        let syncing = state.syncing;
        if syncing || (state.next.is_some() && state.job.is_none()) {
            bar = bar.child(
                row()
                    .id("sync-library-section")
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_full()
                    .bg(self.color(2))
                    .child(if syncing {
                        self.tr("Cancel sync", "同期をキャンセル")
                    } else {
                        self.tr("Sync all", "すべて同期")
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        if s.apple.library.syncing {
                            s.apple.library.cancel();
                        } else {
                            s.apple.library.syncing = true;
                            s.load_more(cx);
                        }
                        cx.notify();
                    })),
            );
        }
        bar = bar.child(self.note(format!("{} {}", state.items.len(), self.tr("items", "件"))));
        page = page.child(bar).child(self.note(format!(
            "{}  ·  {}",
            session.market.to_uppercase(),
            self.tr(
                "Library access only. Protected playback unavailable.",
                "ライブラリのみ。保護された音源の再生は未対応です。"
            )
        )));
        if let Some(title) = &state.title {
            page = page.child(self.heading(title.clone(), 28.));
        }
        let first = state.visible.saturating_sub(50);
        for (n, item) in state.items.iter().enumerate().skip(first).take(50) {
            let meta = [item.artist.as_str(), item.album.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let mut line = row().id(("library-track", n)).py_2().gap_2().child(
                col()
                    .min_w_0()
                    .flex_1()
                    .child(div().truncate().child(item.name.clone()))
                    .child(self.note(meta)),
            );
            if let Some(list) = state.list.as_ref().and_then(|l| l.tracks(item)) {
                let title = item.name.clone();
                line =
                    line.cursor_pointer()
                        .child("›")
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.open_apple_list(list.clone(), Some(title.clone()), cx)
                        }));
            } else if let Some(id) = &item.catalog_id {
                let song = CatalogSong {
                    id: 0,
                    source: echovault_domain::SourceId::Catalog {
                        storefront: session.market.clone(),
                        song: id.clone(),
                    },
                    title: item.name.clone(),
                    artist: item.artist.clone(),
                    saved: false,
                };
                line = line.child(self.apple_actions(n, &song, false, cx));
            }
            page = page.child(line);
        }
        if first > 0 {
            page = page.child(
                row()
                    .id("library-prev")
                    .cursor_pointer()
                    .py_2()
                    .child(self.tr("Previous page", "前のページ"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.apple.library.visible =
                            s.apple.library.visible.saturating_sub(50).max(50);
                        cx.notify();
                    })),
            );
        }
        if state.items.len() > state.visible {
            page = page.child(
                row()
                    .id("library-next")
                    .cursor_pointer()
                    .py_2()
                    .child(self.tr("Next page", "次のページ"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.apple.library.visible += 50;
                        cx.notify();
                    })),
            );
        } else if state.job.is_some() {
            page = page.child(self.note(self.tr("Loading library…", "読み込み中…")));
        } else if state.next.is_some() {
            page = page.child(
                row()
                    .id("library-more")
                    .cursor_pointer()
                    .py_2()
                    .child(if state.error.is_some() {
                        self.tr("Try again", "再試行")
                    } else {
                        self.tr("Load more", "さらに読み込む")
                    })
                    .on_click(cx.listener(|s, _, _, cx| s.load_more(cx))),
            );
        } else if state.items.is_empty() {
            page = page.child(self.note(self.tr("No items here yet.", "項目がありません。")));
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::{ApiError, Issue, Library, List, Section};

    #[test]
    fn expired_grant_discards_pages_and_invalidates_pending_work() {
        let mut state = Library::default();
        for (failure, reason) in [
            (ApiError::Authorization, Issue::Login),
            (ApiError::Developer, Issue::Developer),
        ] {
            let list = List::new(Section::Albums);
            state.next = Some(list.first());
            state.list = Some(list);
            let previous = state.epoch;
            state.failed(failure);
            assert!(state.error == Some(reason));
            assert!(state.next.is_none() && state.list.is_none());
            assert_ne!(state.epoch, previous);
        }
    }

    #[test]
    fn switching_shelves_restores_offset_and_signout_discards_cache() {
        let songs = List::new(Section::Songs);
        let mut state = Library::default();
        state.shelves.push(super::Loaded {
            list: songs.clone(),
            title: None,
            items: vec![],
            visible: 150,
            next: Some(songs.first()),
        });
        assert!(!state.select(songs.clone(), None));
        assert_eq!(state.visible, 150);
        assert_eq!(state.next, Some(songs.first()));
        assert!(state.select(songs, None));
        assert_eq!(state.visible, 50);
        state.shelves.push(super::Loaded {
            list: List::new(Section::Artists),
            title: None,
            items: vec![],
            visible: 50,
            next: None,
        });
        state.reset();
        assert!(state.shelves.is_empty());
    }
    #[test]
    fn transient_failure_preserves_retry_cursor_until_canceled() {
        let cursor = List::new(Section::Playlists).first();
        let mut state = Library {
            next: Some(cursor.clone()),
            ..Default::default()
        };
        state.failed(ApiError::RateLimited);
        assert!(state.error == Some(Issue::Limit));
        assert_eq!(state.next, Some(cursor));
        state.reset();
        assert!(state.error.is_none() && state.next.is_none());
    }
}
