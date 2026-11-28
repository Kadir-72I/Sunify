use crate::components::cover::{cover_box, LruImageCache};
use crate::icons;
use crate::message::Message;
use crate::models::{fmt_time, split_artists, LyricLine, LyricsCandidate, RepeatMode, Route, Track};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{
    button, column, container, mouse_area, rich_text, row, scrollable, span, stack, svg, text,
    text_input, Id, Space,
};
use iced::{
    mouse, Alignment, Border, Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme,
};
use std::sync::Arc;

pub const LYRICS_SCROLL_ID: &str = "lyrics_scroll";

/// Converts actual audio playback position into lyric-file timestamp space,
/// accounting for user/auto offset AND inherently sped-up/slowed YouTube uploads.
#[inline]
pub fn effective_lyric_time(position: f64, offset: f64, tempo_scale: f64) -> f64 {
    let scale = tempo_scale.clamp(0.5, 2.0);
    (position - offset) / scale
}

struct ThinScrubProgram {
    ratio: f32,
    on_seek: bool,
    pulse: f32,
}

#[derive(Default)]
struct ThinScrubState {
    dragging: bool,
}

impl canvas::Program<Message> for ThinScrubProgram {
    type State = ThinScrubState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let publish = |r: f32| {
            if self.on_seek {
                Message::SeekRatio(r)
            } else {
                Message::SetVolume(r)
            }
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.dragging = true;
                    let r = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                    return Some(canvas::Action::publish(publish(r)));
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging {
                    if let Some(pos) = cursor.position_in(bounds) {
                        let r = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                        return Some(canvas::Action::publish(publish(r)));
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
            }
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cy = bounds.height * 0.5;
        let track_h = 4.5;
        let track = Path::rounded_rectangle(
            Point::new(0.0, cy - track_h * 0.5),
            Size::new(bounds.width, track_h),
            Radius::from(3.0),
        );
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.16));

        let fill_w = (bounds.width * self.ratio.clamp(0.0, 1.0)).max(0.0);
        if fill_w > 1.0 {
            if self.on_seek && self.pulse > 0.01 {
                let glow_h = track_h + 4.0 * self.pulse;
                let glow = Path::rounded_rectangle(
                    Point::new(0.0, cy - glow_h * 0.5),
                    Size::new(fill_w, glow_h),
                    Radius::from(4.0),
                );
                frame.fill(&glow, Color::from_rgba(1.0, 1.0, 1.0, 0.16 * self.pulse));
            }
            let fill = Path::rounded_rectangle(
                Point::new(0.0, cy - track_h * 0.5),
                Size::new(fill_w, track_h),
                Radius::from(3.0),
            );
            frame.fill(&fill, Color::from_rgba(1.0, 1.0, 1.0, 0.92));
        }
        vec![frame.into_geometry()]
    }
}

pub fn find_active_line(lines: &[LyricLine], t: f64) -> Option<usize> {
    let mut active = None;
    for (i, l) in lines.iter().enumerate() {
        if l.time <= t {
            active = Some(i);
        } else {
            break;
        }
    }
    active
}

fn instrumental_dots<'a>(anim_phase: f32, is_playing: bool) -> Element<'a, Message> {
    let dot = |idx: usize| {
        let wave = if is_playing {
            0.5 + 0.5 * (anim_phase * 3.4 - idx as f32 * 0.85).sin()
        } else {
            0.35
        };
        let alpha = 0.28 + 0.68 * wave;
        let sz = 8.0 + 3.0 * wave;
        container(Space::new())
            .width(Length::Fixed(sz))
            .height(Length::Fixed(sz))
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    1.0, 1.0, 1.0, alpha,
                ))),
                border: Border {
                    radius: Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            })
    };

    container(
        row![dot(0), dot(1), dot(2)]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([12, 16])
    .into()
}

fn lyric_row_style(is_active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_t, status| {
        let bg = if is_active {
            Some(iced::Background::Color(Color::from_rgba(
                1.0, 1.0, 1.0, 0.055,
            )))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(iced::Background::Color(Color::from_rgba(
                1.0, 1.0, 1.0, 0.045,
            )))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: Color::WHITE,
            border: Border {
                radius: Radius::from(14.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub struct LyricsViewProps<'a> {
    pub track: Option<&'a Track>,
    pub is_playing: bool,
    pub position: f64,
    pub duration: f64,
    pub speed: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub muted: bool,
    pub volume: f32,
    pub candidates: &'a [LyricsCandidate],
    pub source_idx: usize,
    pub source_menu_open: bool,
    pub parsed_lines: &'a Arc<[LyricLine]>,
    pub translations: &'a Arc<[String]>,
    pub show_translation: bool,
    pub translate_lang: &'a str,
    pub lang_menu_open: bool,
    pub romanizations: &'a Arc<[String]>,
    pub show_romanization: bool,
    pub focus_mode: bool,
    pub search_popover_open: bool,
    pub search_title: &'a str,
    pub search_artist: &'a str,
    pub offset: f64,
    pub tempo_scale: f64,
    pub auto_sync_enabled: bool,
    pub sync_pick_mode: bool,
    pub offset_is_auto: bool,
    pub auto_sync_reason: &'a str,
    pub anim_phase: f32,
    pub img_cache: &'a LruImageCache,
}

pub fn view<'a>(p: LyricsViewProps<'a>) -> Element<'a, Message> {
    let track = p.track;
    let is_playing = p.is_playing;
    let position = p.position;
    let duration = p.duration;
    let speed = p.speed;
    let shuffle = p.shuffle;
    let repeat = p.repeat;
    let muted = p.muted;
    let volume = p.volume;
    let candidates = p.candidates;
    let source_idx = p.source_idx;
    let source_menu_open = p.source_menu_open;
    let parsed_lines = p.parsed_lines;
    let translations = p.translations;
    let show_translation = p.show_translation;
    let translate_lang = p.translate_lang;
    let lang_menu_open = p.lang_menu_open;
    let romanizations = p.romanizations;
    let show_romanization = p.show_romanization;
    let focus_mode = p.focus_mode;
    let search_popover_open = p.search_popover_open;
    let search_title = p.search_title;
    let search_artist = p.search_artist;
    let offset = p.offset;
    let tempo_scale = p.tempo_scale;
    let auto_sync_enabled = p.auto_sync_enabled;
    let sync_pick_mode = p.sync_pick_mode;
    let offset_is_auto = p.offset_is_auto;
    let auto_sync_reason = p.auto_sync_reason;
    let anim_phase = p.anim_phase;
    let img_cache = p.img_cache;

    let collapse_btn = button(
        container(svg(icons::handle(icons::CHEVRON_DOWN)).width(16).height(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(theme::glass_btn(999.0, false))
    .on_press(Message::CloseLyrics);

    let src_label = if let Some(c) = candidates.get(source_idx) {
        if candidates.len() > 1 {
            format!("{} ({}/{}) ▾", c.source, source_idx + 1, candidates.len())
        } else {
            format!("{} ▾", c.source)
        }
    } else {
        "Söz Kaynağı Yok".to_string()
    };

    let offset_sign = if offset > 0.05 { "+" } else { "" };
    let offset_label = format!("{offset_sign}{offset:.1}s");

    let mini_btn = |icon: &'static [u8], msg: Message| {
        button(
            container(svg(icons::handle(icon)).width(13).height(13))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .padding(0)
        .style(theme::ghost_btn(999.0, false))
        .on_press(msg)
    };

    let sep = || {
        container(Space::new())
            .width(1)
            .height(14)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    1.0, 1.0, 1.0, 0.18,
                ))),
                ..Default::default()
            })
    };

    let source_trigger = button(text(src_label).size(12).color(TEXT_PRIMARY))
        .padding([3, 9])
        .style(theme::ghost_btn(999.0, source_menu_open))
        .on_press(Message::ToggleLyricsSourceMenu);

    let search_trigger = button(
        row![
            svg(icons::handle(icons::SEARCH)).width(12).height(12),
            text("Ara").size(11.5).color(if search_popover_open {
                Color::from_rgb(0.980, 0.800, 0.082)
            } else {
                TEXT_PRIMARY
            }),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([3, 8])
    .style(theme::ghost_btn(999.0, search_popover_open))
    .on_press(Message::ToggleLyricsSearchPopover);

    let auto_sync_btn = button(
        text(if auto_sync_enabled {
            "Oto Senkron"
        } else {
            "Oto Kapalı"
        })
        .size(11.5)
        .color(if auto_sync_enabled {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([3, 8])
    .style(theme::ghost_btn(999.0, auto_sync_enabled))
    .on_press(Message::ToggleAutoSync);

    let romanize_btn = button(
        text("RO").size(11.5).color(if show_romanization {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([2, 7])
    .style(theme::ghost_btn(999.0, show_romanization))
    .on_press(Message::ToggleLyricsRomanization);

    let lang_code = translate_lang.to_ascii_uppercase();
    let tr_toggle_btn = button(
        text(lang_code).size(11.5).color(if show_translation {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([2, 6])
    .style(theme::ghost_btn(999.0, show_translation))
    .on_press(Message::ToggleLyricsTranslation);

    let tr_lang_btn = button(
        text("▾").size(11).color(if lang_menu_open {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([2, 5])
    .style(theme::ghost_btn(999.0, lang_menu_open))
    .on_press(Message::ToggleLyricsLangMenu);

    let focus_btn = button(
        text("Odak").size(11.5).color(if focus_mode {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([3, 8])
    .style(theme::ghost_btn(999.0, focus_mode))
    .on_press(Message::ToggleLyricsFocusMode);

    let sync_pick_btn = button(
        text("Eşitle").size(11.5).color(if sync_pick_mode {
            Color::from_rgb(0.980, 0.800, 0.082)
        } else {
            TEXT_MUTED
        }),
    )
    .padding([3, 8])
    .style(theme::ghost_btn(999.0, sync_pick_mode))
    .on_press(Message::ToggleLyricsSyncPickMode);

    let mut pill_items: Vec<Element<'a, Message>> = vec![
        source_trigger.into(),
        search_trigger.into(),
        sep().into(),
        auto_sync_btn.into(),
        sync_pick_btn.into(),
        sep().into(),
        button(text("−").size(14).color(TEXT_PRIMARY))
            .padding([2, 7])
            .style(theme::ghost_btn(999.0, false))
            .on_press(Message::LyricsOffsetDelta(-0.2))
            .into(),
        text(offset_label)
            .size(12)
            .color(if offset_is_auto && auto_sync_enabled {
                Color::from_rgb(0.980, 0.800, 0.082)
            } else {
                TEXT_MUTED
            })
            .into(),
        button(text("+").size(14).color(TEXT_PRIMARY))
            .padding([2, 7])
            .style(theme::ghost_btn(999.0, false))
            .on_press(Message::LyricsOffsetDelta(0.2))
            .into(),
        sep().into(),
        romanize_btn.into(),
        row![tr_toggle_btn, tr_lang_btn].spacing(1).into(),
        sep().into(),
        focus_btn.into(),
    ];

    if (speed - 1.0).abs() >= 0.02 {
        pill_items.push(sep().into());
        pill_items.push(
            text(format!("{speed:.2}x"))
                .size(11.5)
                .color(Color::from_rgb(0.980, 0.800, 0.082))
                .into(),
        );
    }

    let center_pill = container(
        iced::widget::Row::with_children(pill_items)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([4, 12])
    .style(theme::glass_pill_style);

    let win_pill = container(
        row![
            mini_btn(icons::WIN_MINIMIZE, Message::MinimizeWindow),
            mini_btn(icons::WIN_MAXIMIZE, Message::MaximizeWindow),
            mini_btn(icons::WIN_CLOSE, Message::CloseWindow),
        ]
        .spacing(2),
    )
    .padding([4, 6])
    .style(theme::glass_pill_style);

    let drag_area = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(36.0)),
    )
    .on_press(Message::DragWindow);

    let sync_sub = if sync_pick_mode {
        "Şu an söylenen satıra tıkla — gecikme anında kilitlenir (veya herhangi bir satıra sağ tıkla)".to_string()
    } else if (tempo_scale - 1.0).abs() >= 0.03 {
        format!("{auto_sync_reason} • Tempo {tempo_scale:.2}x")
    } else {
        auto_sync_reason.to_string()
    };

    let top_bar = stack![
        drag_area,
        row![
            collapse_btn,
            Space::new().width(Length::Fill),
            column![
                center_pill,
                text(sync_sub)
                    .size(10.5)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.45)),
            ]
            .spacing(3)
            .align_x(Alignment::Center),
            Space::new().width(Length::Fill),
            win_pill,
        ]
        .align_y(Alignment::Start),
    ];

    let thumb = track.map(|t| t.thumbnail.as_str()).unwrap_or("");
    let title_str = track
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "Şarkı".to_string());
    let artist_raw = track.map(|t| t.artist.as_str()).unwrap_or("Sanatçı");
    let first_artist = split_artists(artist_raw)
        .into_iter()
        .next()
        .unwrap_or_else(|| "Sanatçı".to_string());

    let mut add_btn = button(
        container(svg(icons::handle(icons::PLUS)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(theme::glass_btn(999.0, false));
    if let Some(t) = track {
        add_btn = add_btn.on_press(Message::OpenAddToPlaylistModal(t.clone()));
    }

    let progress_ratio = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let pulse = if is_playing {
        0.5 + 0.5 * (anim_phase * 2.8).sin()
    } else {
        0.0
    };

    let scrub_bar = Canvas::new(ThinScrubProgram {
        ratio: progress_ratio,
        on_seek: true,
        pulse,
    })
    .width(Length::Fill)
    .height(Length::Fixed(18.0));

    let ctrl_btn = |icon: &'static [u8], active: bool, msg: Message| {
        let inner: Element<'a, Message> = if active {
            column![
                svg(icons::handle(icon)).width(17).height(17),
                container(Space::new())
                    .width(4.0)
                    .height(4.0)
                    .style(|_| container::Style {
                        background: Some(iced::Background::Color(Color::from_rgb(
                            0.980, 0.800, 0.082,
                        ))),
                        border: Border {
                            radius: Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            ]
            .spacing(3)
            .align_x(Alignment::Center)
            .into()
        } else {
            svg(icons::handle(icon)).width(17).height(17).into()
        };
        button(
            container(inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(38.0))
        .padding(0)
        .style(theme::ghost_btn(999.0, active))
        .on_press(msg)
    };

    let play_btn = button(
        container(
            svg(icons::handle(if is_playing {
                icons::PAUSE_DARK
            } else {
                icons::PLAY_DARK
            }))
            .width(19)
            .height(19),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(46.0))
    .height(Length::Fixed(46.0))
    .padding(0)
    .style(theme::white_cta_btn(999.0))
    .on_press(Message::TogglePlay);

    let vol_ratio = if muted { 0.0 } else { volume };
    let vol_bar = Canvas::new(ThinScrubProgram {
        ratio: vol_ratio,
        on_seek: false,
        pulse: 0.0,
    })
    .width(Length::Fixed(128.0))
    .height(Length::Fixed(16.0));

    let repeat_icon = if repeat == RepeatMode::One {
        icons::REPEAT_ONE
    } else {
        icons::REPEAT
    };

    let left_col = container(
        column![
            cover_box(img_cache, thumb, 310.0, 16.0),
            row![
                column![
                    text(title_str.clone()).size(20).color(TEXT_PRIMARY),
                    mouse_area(text(artist_raw.to_string()).size(14).color(TEXT_MUTED))
                        .on_press(Message::Navigate(Route::Artist(first_artist)))
                        .interaction(mouse::Interaction::Pointer),
                ]
                .spacing(3)
                .width(Length::Fill),
                add_btn,
            ]
            .width(Length::Fixed(310.0))
            .align_y(Alignment::Center),
            column![
                scrub_bar,
                row![
                    text(fmt_time(position)).size(11.5).color(TEXT_MUTED),
                    Space::new().width(Length::Fill),
                    text(fmt_time(duration)).size(11.5).color(TEXT_MUTED),
                ]
            ]
            .width(Length::Fixed(310.0))
            .spacing(2),
            row![
                ctrl_btn(icons::SHUFFLE, shuffle, Message::ToggleShuffle),
                ctrl_btn(icons::PREV, false, Message::PlayPrev),
                play_btn,
                ctrl_btn(icons::NEXT, false, Message::PlayNext),
                ctrl_btn(repeat_icon, repeat != RepeatMode::Off, Message::CycleRepeat),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                ctrl_btn(
                    if muted || volume <= 0.01 {
                        icons::VOLUME_MUTED
                    } else {
                        icons::VOLUME_HIGH
                    },
                    false,
                    Message::ToggleMute,
                ),
                vol_bar,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .width(Length::FillPortion(42))
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);

    let plain_lines: Vec<String> = candidates
        .get(source_idx)
        .map(|c| {
            c.plain_lyrics
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let bold_font = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let italic_font = Font {
        weight: iced::font::Weight::Medium,
        style: iced::font::Style::Italic,
        ..Font::DEFAULT
    };

    let mut lyric_items: Vec<Element<'a, Message>> = Vec::new();
    lyric_items.push(Space::new().height(140).into());

    if !parsed_lines.is_empty() {
        let t = effective_lyric_time(position, offset, tempo_scale);
        let active_idx = find_active_line(parsed_lines, t);

        if let Some(first) = parsed_lines.first() {
            if first.time >= 1.5 && t < first.time {
                lyric_items.push(instrumental_dots(anim_phase, is_playing));
            }
        }

        for (i, line) in parsed_lines.iter().enumerate() {
            if i > 0 {
                let prev_end = parsed_lines[i - 1].end_time;
                if (line.time - prev_end) >= 4.5 && t > prev_end + 0.25 && t < line.time {
                    lyric_items.push(instrumental_dots(anim_phase, is_playing));
                }
            }

            let is_active = active_idx == Some(i);
            let is_passed = active_idx.map(|a| i < a).unwrap_or(false);
            let dist = active_idx
                .map(|a| (i as isize - a as isize).unsigned_abs())
                .unwrap_or(i + 1);
            let target_seek = (line.time * tempo_scale + offset).max(0.0);

            let line_align = if focus_mode {
                iced::widget::text::Alignment::Center
            } else if line.speaker == 1 || line.is_backing {
                iced::widget::text::Alignment::Right
            } else {
                iced::widget::text::Alignment::Left
            };
            let col_align = if focus_mode {
                Alignment::Center
            } else if line.speaker == 1 || line.is_backing {
                Alignment::End
            } else {
                Alignment::Start
            };

            let rom_text = if show_romanization {
                romanizations.get(i).filter(|s| !s.is_empty())
            } else {
                None
            };
            let tr_text = if show_translation {
                translations.get(i).filter(|s| !s.is_empty())
            } else {
                None
            };

            let content: Element<'a, Message> = if is_active {
                let font_size = if line.is_backing {
                    if focus_mode { 27.0 } else { 24.0 }
                } else if focus_mode {
                    38.0
                } else {
                    33.0
                };
                let line_font = if line.is_backing { italic_font } else { bold_font };
                let spans: Vec<iced::widget::text::Span<'a, (), Font>> = if !line.words.is_empty() {
                    line.words
                        .iter()
                        .enumerate()
                        .map(|(wi, w)| {
                            let raw_prog = ((t - w.start) / (w.end - w.start).max(0.10))
                                .clamp(0.0, 1.0) as f32;
                            // Smoothstep easing for silky word-by-word illumination
                            let eased = raw_prog * raw_prog * (3.0 - 2.0 * raw_prog);
                            let alpha = 0.34 + 0.66 * eased;
                            let piece = if wi + 1 < line.words.len() {
                                format!("{} ", w.text)
                            } else {
                                w.text.clone()
                            };
                            span(piece)
                                .font(line_font)
                                .size(font_size)
                                .color(Color::from_rgba(0.985, 0.990, 1.0, alpha))
                        })
                        .collect()
                } else {
                    vec![span(line.text.to_string())
                        .font(line_font)
                        .size(font_size)
                        .color(Color::WHITE)]
                };

                let rich = rich_text(spans)
                    .size(font_size)
                    .line_height(1.28)
                    .align_x(line_align)
                    .width(Length::Fill);

                let mut active_col = column![rich]
                    .spacing(5)
                    .align_x(col_align)
                    .width(Length::Fill);
                if let Some(rm) = rom_text {
                    active_col = active_col.push(
                        text(rm.clone())
                            .size(if focus_mode { 16.5 } else { 15.0 })
                            .line_height(1.28)
                            .align_x(line_align)
                            .color(Color::from_rgba(0.75, 0.88, 1.0, 0.85))
                            .width(Length::Fill),
                    );
                }
                if let Some(tr) = tr_text {
                    active_col = active_col.push(
                        text(tr.clone())
                            .size(if focus_mode { 17.0 } else { 15.5 })
                            .line_height(1.3)
                            .align_x(line_align)
                            .color(Color::from_rgba(0.980, 0.800, 0.082, 0.92))
                            .width(Length::Fill),
                    );
                }
                active_col.into()
            } else {
                let base_size: f32 = match dist {
                    1 => if focus_mode { 30.0 } else { 26.5 },
                    2 => if focus_mode { 27.0 } else { 24.5 },
                    3 => if focus_mode { 25.0 } else { 23.0 },
                    _ => if focus_mode { 23.0 } else { 21.5 },
                };
                let font_size = if line.is_backing {
                    (base_size - 4.5).max(17.0)
                } else {
                    base_size
                };
                let mut alpha = match dist {
                    1 => if is_passed { 0.50 } else { 0.56 },
                    2 => 0.35,
                    3 => 0.24,
                    _ => 0.15,
                };
                if line.is_backing {
                    alpha *= 0.82;
                }
                let line_font = if line.is_backing { italic_font } else { bold_font };

                let mut col = column![text(line.text.to_string())
                    .font(line_font)
                    .size(font_size)
                    .line_height(1.28)
                    .align_x(line_align)
                    .color(Color::from_rgba(0.973, 0.980, 0.988, alpha))
                    .width(Length::Fill)]
                .spacing(4)
                .align_x(col_align)
                .width(Length::Fill);

                if dist == 1 {
                    if let Some(rm) = rom_text {
                        col = col.push(
                            text(rm.clone())
                                .size(13.5)
                                .align_x(line_align)
                                .color(Color::from_rgba(0.75, 0.88, 1.0, 0.45))
                                .width(Length::Fill),
                        );
                    }
                    if let Some(tr) = tr_text {
                        col = col.push(
                            text(tr.clone())
                                .size(14.0)
                                .align_x(line_align)
                                .color(Color::from_rgba(0.980, 0.800, 0.082, 0.42))
                                .width(Length::Fill),
                        );
                    }
                }
                col.into()
            };

            let row_btn = button(content)
                .width(Length::Fill)
                .padding(if is_active { [12, 16] } else { [8, 16] })
                .style(lyric_row_style(is_active))
                .on_press(if sync_pick_mode {
                    Message::SyncLyricLineNow(i)
                } else {
                    Message::SeekSeconds(target_seek)
                });

            let row_wrapped = mouse_area(row_btn).on_right_press(Message::SyncLyricLineNow(i));
            lyric_items.push(row_wrapped.into());
        }
    } else if !plain_lines.is_empty() {
        for (i, pl) in plain_lines.iter().enumerate() {
            let mut col = column![text(pl.clone())
                .font(bold_font)
                .size(if focus_mode { 26.0 } else { 24.0 })
                .line_height(1.32)
                .align_x(if focus_mode {
                    iced::widget::text::Alignment::Center
                } else {
                    iced::widget::text::Alignment::Left
                })
                .color(Color::from_rgba(0.973, 0.980, 0.988, 0.82))
                .width(Length::Fill)]
            .spacing(4)
            .width(Length::Fill);
            if show_romanization {
                if let Some(rm) = romanizations.get(i).filter(|s| !s.is_empty()) {
                    col = col.push(
                        text(rm.clone())
                            .size(14.0)
                            .color(Color::from_rgba(0.75, 0.88, 1.0, 0.72)),
                    );
                }
            }
            if show_translation {
                if let Some(tr) = translations.get(i).filter(|s| !s.is_empty()) {
                    col = col.push(
                        text(tr.clone())
                            .size(14.5)
                            .color(Color::from_rgba(0.980, 0.800, 0.082, 0.82)),
                    );
                }
            }
            lyric_items.push(container(col).padding([6, 16]).into());
        }
    } else {
        lyric_items.push(
            container(
                text("Bu parça için şarkı sözü bulunamadı.")
                    .size(20)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.50)),
            )
            .padding([60, 16])
            .into(),
        );
    }

    lyric_items.push(Space::new().height(220).into());

    let lyrics_scroller = scrollable(
        iced::widget::Column::with_children(lyric_items)
            .spacing(6)
            .width(Length::Fill),
    )
    .id(Id::new(LYRICS_SCROLL_ID))
    .direction(theme::hidden_v_scroll())
    .width(Length::Fill)
    .height(Length::Fill);

    let main_body: Element<'a, Message> = if focus_mode {
        let mini_scrub = Canvas::new(ThinScrubProgram {
            ratio: progress_ratio,
            on_seek: true,
            pulse,
        })
        .width(Length::Fill)
        .height(Length::Fixed(12.0));

        let focus_bar = container(
            row![
                cover_box(img_cache, thumb, 38.0, 8.0),
                column![
                    text(title_str).size(13.5).color(TEXT_PRIMARY),
                    text(artist_raw.to_string()).size(11.5).color(TEXT_MUTED),
                ]
                .spacing(1)
                .width(Length::Fixed(180.0)),
                column![
                    mini_scrub,
                    row![
                        text(fmt_time(position)).size(10.5).color(TEXT_MUTED),
                        Space::new().width(Length::Fill),
                        text(fmt_time(duration)).size(10.5).color(TEXT_MUTED),
                    ],
                ]
                .spacing(2)
                .width(Length::Fill),
                row![
                    ctrl_btn(icons::PREV, false, Message::PlayPrev),
                    button(
                        container(
                            svg(icons::handle(if is_playing {
                                icons::PAUSE_DARK
                            } else {
                                icons::PLAY_DARK
                            }))
                            .width(15)
                            .height(15),
                        )
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fixed(36.0))
                    .height(Length::Fixed(36.0))
                    .padding(0)
                    .style(theme::white_cta_btn(999.0))
                    .on_press(Message::TogglePlay),
                    ctrl_btn(icons::NEXT, false, Message::PlayNext),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .max_width(760.0)
        .padding([8, 16])
        .style(theme::glass_pill_style);

        column![
            container(lyrics_scroller)
                .max_width(820.0)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([8, 20]),
            container(focus_bar)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        ]
        .spacing(10)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        let right_col = container(lyrics_scroller)
            .width(Length::FillPortion(58))
            .height(Length::Fill)
            .padding([8, 20]);

        row![left_col, right_col]
            .spacing(24)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let base_layout = container(column![top_bar, main_body].spacing(12))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([16, 22]);

    if source_menu_open && !candidates.is_empty() {
        let mut menu_col = column![].spacing(4).width(Length::Fixed(275.0));
        for (idx, c) in candidates.iter().enumerate() {
            let active = idx == source_idx;
            let synced = c.synced_lyrics.trim();
            let badge = if !synced.is_empty() {
                if (synced.contains('<') && synced.contains('>'))
                    || (synced.contains('[') && synced.contains('(') && synced.contains(','))
                {
                    "Kelime"
                } else {
                    "Senkron"
                }
            } else {
                "Düz"
            };
            let item_btn = button(
                row![
                    text(c.source.clone()).size(12.5).color(if active {
                        Color::from_rgb(0.980, 0.800, 0.082)
                    } else {
                        TEXT_PRIMARY
                    }),
                    Space::new().width(Length::Fill),
                    text(badge).size(10.5).color(TEXT_MUTED),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(theme::ghost_btn(10.0, active))
            .on_press(Message::SelectLyricsSource(idx));
            menu_col = menu_col.push(item_btn);
        }

        let dropdown_card = container(menu_col)
            .padding(8)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.075, 0.078, 0.105, 0.96,
                ))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: Radius::from(14.0),
                },
                ..Default::default()
            });

        let backdrop = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::ToggleLyricsSourceMenu);

        let positioned_menu = container(dropdown_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 58.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Start);

        stack![base_layout, backdrop, positioned_menu].into()
    } else if lang_menu_open {
        let langs = [
            ("tr", "Türkçe (TR)"),
            ("en", "English (EN)"),
            ("de", "Deutsch (DE)"),
            ("fr", "Français (FR)"),
            ("es", "Español (ES)"),
            ("ru", "Русский (RU)"),
            ("ja", "日本語 (JA)"),
            ("ko", "한국어 (KO)"),
        ];
        let mut menu_col = column![].spacing(3).width(Length::Fixed(185.0));
        for (code, label) in langs {
            let active = translate_lang.eq_ignore_ascii_case(code);
            let item_btn = button(text(label).size(12.5).color(if active {
                Color::from_rgb(0.980, 0.800, 0.082)
            } else {
                TEXT_PRIMARY
            }))
            .width(Length::Fill)
            .padding([7, 12])
            .style(theme::ghost_btn(10.0, active))
            .on_press(Message::SetLyricsTranslateLang(code.to_string()));
            menu_col = menu_col.push(item_btn);
        }

        let dropdown_card = container(menu_col)
            .padding(8)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.075, 0.078, 0.105, 0.96,
                ))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: Radius::from(14.0),
                },
                ..Default::default()
            });

        let backdrop = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::ToggleLyricsLangMenu);

        let positioned_menu = container(dropdown_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 58.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Start);

        stack![base_layout, backdrop, positioned_menu].into()
    } else if search_popover_open {
        let card = container(
            column![
                text("Manuel Söz Arama & Yerel .LRC")
                    .size(14.5)
                    .color(TEXT_PRIMARY),
                text_input("Şarkı adı...", search_title)
                    .on_input(Message::LyricsSearchTitleChanged)
                    .on_submit(Message::SubmitManualLyricsSearch)
                    .padding([8, 12])
                    .style(theme::glass_input_style),
                text_input("Sanatçı adı...", search_artist)
                    .on_input(Message::LyricsSearchArtistChanged)
                    .on_submit(Message::SubmitManualLyricsSearch)
                    .padding([8, 12])
                    .style(theme::glass_input_style),
                row![
                    button(text("Yerel .lrc Kaydet").size(12).color(TEXT_PRIMARY))
                        .padding([7, 12])
                        .style(theme::glass_btn(999.0, false))
                        .on_press(Message::SaveCurrentLyricsLrc),
                    Space::new().width(Length::Fill),
                    button(text("Sözleri Ara").size(12).color(Color::from_rgb(0.05, 0.05, 0.08)))
                        .padding([7, 16])
                        .style(theme::white_cta_btn(999.0))
                        .on_press(Message::SubmitManualLyricsSearch),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(10)
            .width(Length::Fixed(340.0)),
        )
        .padding(14)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.075, 0.078, 0.105, 0.97,
            ))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        });

        let backdrop = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::ToggleLyricsSearchPopover);

        let positioned = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 58.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Start);

        stack![base_layout, backdrop, positioned].into()
    } else {
        base_layout.into()
    }
}
