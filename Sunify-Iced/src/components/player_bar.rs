use crate::colors::AmbientPalette;
use crate::components::cover::{circular_avatar, cover_box, LruImageCache};
use crate::icons;
use crate::message::Message;
use crate::models::{split_artists, RepeatMode, Route, Track};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{button, column, container, mouse_area, row, stack, svg, text, Space};
use iced::{mouse, Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use std::collections::HashMap;

struct BarFillProgram {
    progress: f32,
}

#[derive(Default)]
struct BarScrubState {
    dragging: bool,
}

impl canvas::Program<Message> for BarFillProgram {
    type State = BarScrubState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.dragging = true;
                    let ratio = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                    return Some(
                        canvas::Action::publish(Message::SeekRatio(ratio)).and_capture(),
                    );
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging {
                    if let Some(pos) = cursor.position_in(bounds) {
                        let ratio = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                        return Some(
                            canvas::Action::publish(Message::SeekRatio(ratio)).and_capture(),
                        );
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    return Some(canvas::Action::capture());
                }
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
        let pct = self.progress.clamp(0.0, 1.0);
        if pct > 0.001 {
            let fill_w = bounds.width * pct;
            let fill_rect = Path::rounded_rectangle(
                Point::ORIGIN,
                Size::new(fill_w, bounds.height),
                Radius::from(16.0),
            );
            frame.fill(&fill_rect, Color::from_rgba(1.0, 1.0, 1.0, 0.12));
        }
        vec![frame.into_geometry()]
    }
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    track: Option<&Track>,
    is_playing: bool,
    position: f64,
    duration: f64,
    is_liked: bool,
    shuffle: bool,
    repeat: RepeatMode,
    muted: bool,
    volume: f32,
    eq_open: bool,
    queue_open: bool,
    vol_open: bool,
    palette: AmbientPalette,
    img_cache: &LruImageCache,
    artist_avatars: &HashMap<String, String>,
) -> Element<'a, Message> {
    let progress = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let thumb_url = track.map(|t| t.thumbnail.as_str()).unwrap_or("");
    let title_str = track
        .map(|t| t.title.clone())
        .unwrap_or_else(|| "Şarkı seçilmedi".to_string());
    let artist_raw = track
        .map(|t| t.artist.as_str())
        .unwrap_or("Sunify");
    let artists = split_artists(artist_raw);

    // Clickable album cover -> opens Fullscreen Lyrics View
    let cover_el = mouse_area(cover_box(img_cache, thumb_url, 42.0, 8.0))
        .on_press(Message::OpenLyrics)
        .interaction(mouse::Interaction::Pointer);

    // Overlapping tiny circular artist avatars + clickable artist names
    let mut avatar_stack_row = row![].spacing(0).align_y(Alignment::Center);
    for a in artists.iter().take(3) {
        let av_url = artist_avatars
            .get(&a.to_lowercase())
            .map(|s| s.as_str())
            .unwrap_or(thumb_url);
        avatar_stack_row = avatar_stack_row.push(circular_avatar(img_cache, av_url, 16.0));
    }

    let mut artist_links_row = row![].spacing(4).align_y(Alignment::Center);
    for (idx, a) in artists.iter().take(2).enumerate() {
        let name_owned = a.clone();
        let label = if idx == 0 && artists.len() > 1 {
            format!("{name_owned},")
        } else {
            name_owned.clone()
        };
        let link = mouse_area(
            text(label)
                .size(11.5)
                .color(TEXT_MUTED),
        )
        .on_press(Message::Navigate(Route::Artist(name_owned)))
        .interaction(mouse::Interaction::Pointer);
        artist_links_row = artist_links_row.push(link);
    }

    let like_icon = if is_liked {
        icons::HEART_FILLED
    } else {
        icons::HEART_OUTLINE
    };
    let like_btn = if let Some(t) = track {
        button(
            container(svg(icons::handle(like_icon)).width(16).height(16))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0))
        .padding(0)
        .style(theme::ghost_btn(8.0, is_liked))
        .on_press(Message::ToggleLike(t.clone()))
    } else {
        button(
            container(svg(icons::handle(like_icon)).width(16).height(16))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(30.0))
        .height(Length::Fixed(30.0))
        .padding(0)
        .style(theme::ghost_btn(8.0, false))
    };

    let left_section = row![
        cover_el,
        column![
            text(title_str).size(13.5).color(TEXT_PRIMARY),
            row![avatar_stack_row, artist_links_row]
                .spacing(6)
                .align_y(Alignment::Center),
        ]
        .spacing(2)
        .width(Length::FillPortion(1)),
        like_btn,
    ]
    .spacing(11)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(1));

    // Center Controls
    let prev_btn = button(
        container(svg(icons::handle(icons::PREV)).width(16).height(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(32.0))
    .height(Length::Fixed(32.0))
    .padding(0)
    .style(theme::ghost_btn(8.0, false))
    .on_press(Message::PlayPrev);

    let play_icon = if is_playing {
        icons::PAUSE_DARK
    } else {
        icons::PLAY_DARK
    };
    let play_btn = button(
        container(svg(icons::handle(play_icon)).width(16).height(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(36.0))
    .padding(0)
    .style(theme::white_cta_btn(999.0))
    .on_press(Message::TogglePlay);

    let next_btn = button(
        container(svg(icons::handle(icons::NEXT)).width(16).height(16))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(32.0))
    .height(Length::Fixed(32.0))
    .padding(0)
    .style(theme::ghost_btn(8.0, false))
    .on_press(Message::PlayNext);

    let center_section = row![prev_btn, play_btn, next_btn]
        .spacing(12)
        .align_y(Alignment::Center);

    // Right Utility Pill
    let util_btn = |icon_bytes: &'static [u8], active: bool, with_dot: bool, msg: Message| {
        let inner: Element<'a, Message> = if with_dot && active {
            column![
                svg(icons::handle(icon_bytes)).width(15).height(15),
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
            .spacing(2)
            .align_x(Alignment::Center)
            .into()
        } else {
            svg(icons::handle(icon_bytes)).width(15).height(15).into()
        };
        let centered = container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        button(centered)
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .padding(0)
            .style(theme::ghost_btn(8.0, active))
            .on_press(msg)
    };

    let vol_icon = if muted || volume <= 0.01 {
        icons::VOLUME_MUTED
    } else {
        icons::VOLUME_HIGH
    };
    let repeat_icon = if repeat == RepeatMode::One {
        icons::REPEAT_ONE
    } else {
        icons::REPEAT
    };

    let divider = container(Space::new())
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(16.0))
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
            ..Default::default()
        });

    let right_pill = container(
        row![
            util_btn(icons::SHUFFLE, shuffle, true, Message::ToggleShuffle),
            util_btn(repeat_icon, repeat != RepeatMode::Off, true, Message::CycleRepeat),
            util_btn(icons::SLIDERS_EQ, eq_open, false, Message::ToggleEqPopover),
            util_btn(icons::LYRICS, false, false, Message::OpenLyrics),
            util_btn(vol_icon, vol_open, false, Message::ToggleVolumePopover),
            util_btn(icons::EXPAND, false, false, Message::OpenLyrics),
            container(divider).padding([0, 3]),
            util_btn(icons::QUEUE, queue_open, false, Message::ToggleQueueDrawer),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding([3, 6])
    .style(|_| container::Style {
        background: Some(iced::Background::Color(Color::from_rgba(
            0.075, 0.078, 0.105, 0.96,
        ))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            width: 1.0,
            radius: Radius::from(12.0),
        },
        ..Default::default()
    });

    let right_section = container(right_pill)
        .width(Length::FillPortion(1))
        .align_x(Alignment::End)
        .align_y(Alignment::Center);

    let foreground = container(
        row![left_section, center_section, right_section]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([0, 14])
    .align_y(Alignment::Center);

    let fill_layer = Canvas::new(BarFillProgram { progress })
        .width(Length::Fill)
        .height(Length::Fill);

    container(stack![fill_layer, foreground])
        .width(Length::Fill)
        .height(Length::Fixed(64.0))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(palette.tinted_glass(
                0.068, 0.070, 0.095, 0.18, 0.80,
            ))),
            border: Border {
                color: Color::from_rgba(
                    palette.primary.r * 0.35 + 0.65,
                    palette.primary.g * 0.35 + 0.65,
                    palette.primary.b * 0.35 + 0.65,
                    0.16,
                ),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        })
        .into()
}
