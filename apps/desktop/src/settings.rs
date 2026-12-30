use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use icons::*;
use std::io::Cursor;

const TABS: [(&str, &str, &str, &str); 6] = [
    ("general", "General", "一般", SLIDERS_VERTICAL),
    ("appearance", "Appearance", "外観", PALETTE),
    ("playback", "Playback", "再生", CIRCLE_PLAY),
    ("connectors", "Connectors", "連携サービス", LINK),
    ("shortcuts", "Shortcuts", "ショートカット", KEYBOARD),
    ("about", "About", "情報", INFO),
];
const PREFIX: &str = "data:image/png;base64,";
type Picture = (String, Arc<RenderImage>);
fn picture(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() > 16 * 1024 * 1024 {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut rgba = reader
        .decode()
        .ok()?
        .resize_to_fill(128, 128, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let mut buf = Cursor::new(Vec::new());
    rgba.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    for p in rgba.pixels_mut() {
        p.0.swap(0, 2);
    }
    Some((
        format!("{PREFIX}{}", STANDARD.encode(buf.into_inner())),
        Arc::new(RenderImage::new([image::Frame::new(rgba)])),
    ))
}
pub struct Settings {
    tab: usize,
    pub other: field::Editor,
    avatar: Option<Arc<RenderImage>>,
    name: String,
    saved: Option<std::time::Instant>,
}
impl Settings {
    pub fn load(player: &Runtime) -> Self {
        let tab = player
            .db
            .preference("settingsTab", None)
            .ok()
            .flatten()
            .and_then(|id| TABS.iter().position(|t| t.0 == id))
            .unwrap_or_default();
        let (name, data) = player.db.profile().unwrap_or_default();
        let avatar = data.and_then(|s| {
            let data = s.strip_prefix(PREFIX)?;
            if data.len() > 128 * 1024 {
                return None;
            }
            picture(&STANDARD.decode(data).ok()?).map(|p| p.1)
        });
        let mut other = field::Editor::default();
        other.set(name.clone());
        other.blur();
        Self {
            tab,
            other,
            avatar,
            name,
            saved: None,
        }
    }
}

impl Shell {
    pub fn select_tab(&mut self, index: usize) {
        self.settings.tab = index;
        let _ = self
            .player
            .db
            .preference("settingsTab", Some(TABS[index].0));
    }
    pub fn setting_commands(&self, q: &str, items: &mut Vec<search::Item>) {
        for (i, &(_, en, ja, icon)) in TABS.iter().enumerate() {
            let label = self.tr(en, ja);
            if label.to_lowercase().contains(q) {
                items.push((label, icon, Some(Intent::Tab(i))));
            }
        }
        for (en, ja, index) in [
            ("Display language", "表示言語", 0),
            ("Welcome tour", "ウェルカムツアー", 0),
            ("Theme", "テーマ", 1),
            ("Motion", "モーション", 1),
            ("Apple Music", "Apple Music", 3),
        ] {
            let label = self.tr(en, ja);
            if label.to_lowercase().contains(q) {
                items.push((label, TABS[index].3, Some(Intent::Tab(index))));
            }
        }
    }
    pub fn focus_input(&mut self, target: Target) {
        if self.input != target {
            self.finish_input();
            if target != Target::Search {
                let other = if target == Target::List {
                    &mut self.nav.filter
                } else {
                    &mut self.settings.other
                };
                std::mem::swap(&mut self.editor, other);
                self.input = target;
            }
        }
        self.editor.active = true;
    }
    pub fn finish_input(&mut self) {
        self.editor.blur();
        if self.input == Target::Search {
            return;
        }
        if self.input == Target::List {
            std::mem::swap(&mut self.editor, &mut self.nav.filter);
            self.input = Target::Search;
            return;
        }
        let mut left = 40;
        let mut name: String = self
            .editor
            .text
            .trim()
            .chars()
            .take_while(|c| {
                left -= c.len_utf16() as i32;
                left >= 0
            })
            .collect();
        if name != self.settings.name {
            match self
                .player
                .db
                .profile()
                .and_then(|(_, avatar)| self.player.db.set_profile(&name, avatar.as_deref()))
            {
                Ok(()) => {
                    self.settings.name = name.clone();
                    self.settings.saved = Some(std::time::Instant::now());
                    self.home_data.reload(&self.player);
                }
                Err(_) => {
                    self.player.error = Some("Could not save display name".into());
                    name.clone_from(&self.settings.name);
                }
            }
        }
        self.editor.set(name);
        self.editor.blur();
        std::mem::swap(&mut self.editor, &mut self.settings.other);
        self.input = Target::Search;
    }
    pub fn expire_saved(&mut self) -> bool {
        if self
            .settings
            .saved
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.settings.saved = None;
            true
        } else {
            false
        }
    }
    fn avatar(&mut self, img: Option<Picture>) {
        if self
            .player
            .db
            .set_profile(&self.settings.name, img.as_ref().map(|p| p.0.as_str()))
            .is_ok()
        {
            self.settings.avatar = img.map(|p| p.1);
        } else {
            self.player.error = Some("Could not update profile picture".into());
        }
    }
    fn choose_avatar(&self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = prompt.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let p = cx
                .background_executor()
                .spawn(async move {
                    use std::io::Read;
                    let file = std::fs::File::open(path).ok()?;
                    if !file.metadata().ok()?.is_file() {
                        return None;
                    }
                    let mut data = Vec::new();
                    file.take(16 * 1024 * 1024 + 1)
                        .read_to_end(&mut data)
                        .ok()?;
                    picture(&data)
                })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                if p.is_some() {
                    s.avatar(p);
                } else {
                    s.player.error = Some(
                        s.tr("Could not open image", "画像を開けませんでした")
                            .into(),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn avatar_icon(&self, size: f32) -> Div {
        let d = row()
            .justify_center()
            .size(px(size))
            .rounded_full()
            .overflow_hidden();
        if let Some(a) = self.settings.avatar.clone() {
            d.child(img(a).size_full().rounded_full())
        } else {
            d.child(
                svg()
                    .data(CIRCLE_USER.as_bytes())
                    .text_color(self.color(5))
                    .size(px(size * 0.68)),
            )
        }
    }
    pub fn profile_icon(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        self.button("profile", Intent::Go(Page::Profile), cx)
            .size(px(36.))
            .child(self.avatar_icon(30.))
    }
    pub fn apple_unavailable(&self, cx: &mut Context<Self>) -> Div {
        col()
            .size_full()
            .gap_5()
            .child(self.heading("Apple Music", 46.))
            .child(
                col()
                    .items_center()
                    .gap_3()
                    .py_16()
                    .child(
                        row()
                            .justify_center()
                            .size(px(56.))
                            .rounded_full()
                            .bg(self.color(2))
                            .child(
                                svg()
                                    .size(px(28.))
                                    .text_color(self.color(5))
                                    .data(CABLE.as_bytes()),
                            ),
                    )
                    .child(
                        self.heading(self.tr("Connect Apple Music", "Apple Music に接続"), 26.),
                    )
                    .child(self.note(self.tr("Sign in directly with Apple. Library access is separate. Protected playback is unavailable.","Apple に直接サインインします。ライブラリへの接続は別途必要です。保護された音源の再生は未対応です。")))
                    .child(self.sign_in_button(cx))
                    .child(row().id("apple-saved-library").cursor_pointer().child(self.tr("Saved in EchoVault","EchoVault に保存"))
                        .on_click(cx.listener(|s,_,_,cx|{s.apple.show_saved();cx.notify();})))
                    .child(
                        row()
                            .id("public-charts")
                            .cursor_pointer()
                            .rounded_full()
                            .px_4()
                            .py_2()
                            .bg(self.color(4))
                            .text_color(self.color(0))
                            .child(self.tr("Browse public charts", "公開チャートを見る"))
                            .on_click(cx.listener(|s, _, _, cx| s.load_chart(cx))),
                    ),
            )
    }
    fn setting_card(&self, title: &'static str, description: &'static str) -> Div {
        self.card()
            .p_5()
            .gap_3()
            .flex_none()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child(title),
            )
            .when(!description.is_empty(), |d| d.child(self.note(description)))
    }
    fn setting_action(
        &self,
        id: &'static str,
        label: &'static str,
        action: Intent,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.button(id, action, cx)
            .h(px(34.))
            .px_4()
            .bg(self.color(2))
            .child(label)
    }
    fn general(&self, cx: &mut Context<Self>) -> Div {
        col()
            .gap_4()
            .child(self.note(self.tr(
                "Your name, picture and display language. Changes apply immediately.",
                "名前、画像、表示言語。変更はすぐに反映されます。",
            )))
            .child(
                self.setting_card(
                    self.tr("Profile", "プロフィール"),
                    self.tr(
                        "Shown in the Home greeting.",
                        "ホームのあいさつに表示されます。",
                    ),
                )
                .child(
                    row()
                        .gap_3()
                        .child(
                            row()
                                .w(px(320.))
                                .rounded_lg()
                                .px_4()
                                .py_3()
                                .border_1()
                                .border_color(self.color(3))
                                .bg(self.color(0))
                                .child(self.field(
                                    Target::Name,
                                    self.tr("Enter your name", "名前を入力"),
                                    cx,
                                )),
                        )
                        .when(self.settings.saved.is_some(), |d| {
                            d.child(
                                self.note(self.tr("Saved", "保存しました"))
                                    .text_color(rgb(0x39b980)),
                            )
                        }),
                )
                .child(
                    row()
                        .gap_3()
                        .child(self.avatar_icon(56.))
                        .child(
                            row()
                                .id("pick-image")
                                .cursor_pointer()
                                .px_4()
                                .h(px(32.))
                                .bg(self.color(2))
                                .rounded_full()
                                .child(self.tr("Choose image", "画像を選択"))
                                .on_click(cx.listener(|s, _, _, cx| s.choose_avatar(cx))),
                        )
                        .when(self.settings.avatar.is_some(), |d| {
                            d.child(
                                row()
                                    .id("remove-image")
                                    .cursor_pointer()
                                    .child(self.tr("Remove image", "画像を削除"))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.avatar(None);
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
            )
            .child(
                self.setting_card(
                    self.tr("Display language", "表示言語"),
                    self.tr("The language of menus and labels", "メニューやラベルの言語"),
                )
                .child(row().child(self.setting_action(
                    "locale",
                    if self.ja { "日本語" } else { "English" },
                    Intent::Locale,
                    cx,
                ))),
            )
            .child(
                self.setting_card(self.tr("Artist countries", "アーティストの国"), "")
                    .child(self.consent_text())
                    .child(row().child(self.lookup_switch(cx, false))),
            )
            .child(
                self.setting_card(
                    self.tr("Welcome tour", "ウェルカムツアー"),
                    self.tr(
                        "A short walkthrough of the main parts of EchoVault.",
                        "EchoVault の主な機能を短く案内します。",
                    ),
                )
                .child(row().child(self.setting_action(
                    "replay",
                    self.tr("Replay tour", "ツアーをもう一度見る"),
                    Intent::Tour(Some(0)),
                    cx,
                ))),
            )
    }

    pub fn settings_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let active = self.settings.tab;
        let mut tabs = row()
            .gap(px(2.))
            .p_1()
            .bg(self.color(2))
            .rounded_full()
            .border_1()
            .border_color(self.color(3));
        for (i, &(_, en, ja, icon)) in TABS.iter().enumerate() {
            tabs = tabs.child(
                self.button(("tab", i), Intent::Tab(i), cx)
                    .h(px(32.))
                    .px(px(if width < 440. { 7. } else { 12. }))
                    .gap_2()
                    .text_size(px(13.))
                    .when(i == active, |d| {
                        d.bg(self.color(4)).text_color(self.color(0))
                    })
                    .child(
                        svg()
                            .data(icon.as_bytes())
                            .size(px(15.))
                            .text_color(self.color(if i == active { 0 } else { 5 })),
                    )
                    .when(width > 688. || i == active, |d| d.child(self.tr(en, ja))),
            );
        }
        let panel = match active {
            0 => self.general(cx),
            1 => col()
                .gap_4()
                .child(self.setting_card(self.tr("Theme", "テーマ"), "").child(
                    row().gap_2().child(self.setting_action(
                        "theme-choice",
                        if self.light { "Paper" } else { "Obsidian" },
                        Intent::Theme,
                        cx,
                    )),
                ))
                .child(
                    self.setting_card(self.tr("Motion", "モーション"), "")
                        .child(row().child(self.setting_action(
                            "motion",
                            if self.layout.reduced_motion {
                                self.tr("Reduced motion", "視差効果を減らす")
                            } else {
                                self.tr("Motion", "モーション")
                            },
                            Intent::Motion,
                            cx,
                        ))),
                ),
            2 => col().gap_4().child(
                self.setting_card(self.tr("Audio", "オーディオ"), "").child(
                    row()
                        .gap_2()
                        .child(self.setting_action(
                            "signal-path",
                            self.tr("Signal path", "信号経路"),
                            Intent::Popup(controls::Popup::Signal),
                            cx,
                        ))
                        .child(self.setting_action(
                            "equalizer",
                            self.tr("Equalizer", "イコライザー"),
                            Intent::Popup(controls::Popup::Equalizer),
                            cx,
                        )),
                ),
            ),
            3 => col()
                .gap_4()
                .child(
                    self.setting_card(self.tr("Local files", "ローカルファイル"), "")
                        .child(row().child(self.setting_action(
                            "media-folders",
                            self.tr("Media folders", "メディアフォルダ"),
                            Intent::Go(Page::Media),
                            cx,
                        ))),
                )
                .child(
                    self.setting_card(
                        "Apple Music",
                        self.tr("Connect Apple Music", "Apple Music に接続"),
                    )
                    .child(row().child(self.setting_action(
                        "show-apple",
                        "Apple Music",
                        Intent::Go(Page::Apple),
                        cx,
                    ))),
                ),
            4 => {
                let mut shortcuts = col().gap_3();
                for (key, en, ja) in [
                    ("Ctrl K", "Search", "検索"),
                    ("Space", "Play / Pause", "再生 / 一時停止"),
                    ("Ctrl 1", "Home", "ホーム"),
                    ("Ctrl 2", "All Songs", "すべての曲"),
                    ("Ctrl 3", "Artists", "アーティスト"),
                    ("Ctrl 4", "Playlists", "プレイリスト"),
                    ("M", "Mute", "ミュート"),
                    ("S", "Shuffle", "シャッフル"),
                    ("R", "Repeat", "リピート"),
                ] {
                    shortcuts = shortcuts.child(
                        row()
                            .justify_between()
                            .border_b_1()
                            .border_color(self.color(3))
                            .py_2()
                            .child(self.tr(en, ja))
                            .child(self.note(key)),
                    );
                }
                shortcuts
            }
            _ => self.setting_card("EchoVault", env!("CARGO_PKG_VERSION")),
        };
        col()
            .size_full()
            .pt_5()
            .gap_3()
            .items_center()
            .child(tabs.flex_none())
            .child(
                col()
                    .id(("settings-scroll", active))
                    .w_full()
                    .items_center()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_6()
                    .pb_6()
                    .child(
                        col()
                            .flex_none()
                            .w_full()
                            .max_w(px(720.))
                            .gap_3()
                            .child(self.heading(self.tr(TABS[active].1, TABS[active].2), 32.))
                            .child(panel),
                    ),
            )
    }
}
pub fn verify(stage: u8, frame: u8, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
        if frame<3{cx.notify();verify(stage,frame+1,w,cx);return;}
        match stage{
            0=>{capture(w,"apple-unavailable");s.act(Intent::Go(Page::Profile),w);}
            1=>{s.focus_input(Target::Name);s.editor.start(String::new());s.replace_text_in_range(None,"  Haru 夜  ",w,cx);}
            2=>{s.search_key(&Keystroke::parse("enter").unwrap(),w,cx);assert_eq!(s.player.db.profile().unwrap().0,"Haru 夜");assert_eq!(s.query,"haru");}
            3=>{capture(w,"profile");s.act(Intent::Tab(1),w);}
            4=>{assert_eq!(Settings::load(&s.player).tab,1);s.act(Intent::Tab(3),w);}
            5=>{capture(w,"connectors");s.act(Intent::Tab(0),w);s.act(Intent::Locale,w);}
            6=>{capture(w,"general-ja");s.act(Intent::Locale,w);println!("PASS Apple unavailable state, Unicode display name, settings tabs, persisted selection and JA");s.act(Intent::Go(Page::Stats),w);cx.notify();navigation::verify(0,0,w,cx);return;}
            _=>unreachable!()
        }
        cx.notify();verify(stage+1,0,w,cx);
    });
}

#[cfg(test)]
mod tests {
    use super::{Cursor, PREFIX, STANDARD, picture};
    use base64::Engine as _;
    #[test]
    fn image_is_cropped_and_encoded_without_a_path() {
        let mut data = Cursor::new(Vec::new());
        image::RgbaImage::new(96, 160)
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        let (url, _) = picture(&data.into_inner()).unwrap();
        let decoded = STANDARD.decode(url.strip_prefix(PREFIX).unwrap()).unwrap();
        let image = image::load_from_memory(&decoded).unwrap();
        assert_eq!((image.width(), image.height()), (128, 128));
        assert!(picture(&[0; 128]).is_none());
    }
}
