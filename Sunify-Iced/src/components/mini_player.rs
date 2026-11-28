use crate::components::cover::{cover_box, LruImageCache};
use crate::icons;
use crate::message::Message;
use crate::models::Track;
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{button, column, container, mouse_area, row, stack, svg, text, Space};
use iced::{mouse, Alignment, Border, Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme};

struct MiniProgressBg {
    ratio: f32,
}

impl canvas::Program<Message> for MiniProgressBg {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);
        let fill_w = (w * self.ratio.clamp(0.0, 1.0)).max(0.0);
        if fill_w > 1.0 {
            let rect = Path::rounded_rectangle(
                Point::ORIGIN,
                Size::new(fill_w, h),
                Radius::from(15.0),
            );
            frame.fill(&rect, Color::from_rgba(1.0, 1.0, 1.0, 0.055));
        }
        vec![frame.into_geometry()]
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn view<'a>(
    track: Option<&Track>,
    is_playing: bool,
    position: f64,
    duration: f64,
    is_liked: bool,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let ratio = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    let thumb = track.map(|t| t.thumbnail.as_str()).unwrap_or("");
    let title = track
        .map(|t| truncate_chars(&t.title, 16))
        .unwrap_or_else(|| "Sunify".to_string());
    let artist = track
        .map(|t| truncate_chars(&t.artist, 20))
        .unwrap_or_else(|| "Müzik Çalıyor".to_string());

    let bold_font = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };

    let cover_btn = mouse_area(cover_box(img_cache, thumb, 36.0, 8.0))
        .on_press(Message::RestoreMainWindow)
        .interaction(mouse::Interaction::Pointer);

    let title_drag = mouse_area(
        column![
            text(title).font(bold_font).size(12.5).color(TEXT_PRIMARY),
            text(artist).size(10.5).color(TEXT_MUTED),
        ]
        .spacing(1)
        .width(Length::Fill),
    )
    .on_press(Message::DragMiniWindow);

    let mut like_btn = button(
        container(
            svg(icons::handle(if is_liked {
                icons::HEART_FILLED
            } else {
                icons::HEART_OUTLINE
            }))
            .width(13)
            .height(13),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(24.0))
    .height(Length::Fixed(24.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false));
    if let Some(t) = track {
        like_btn = like_btn.on_press(Message::ToggleLike(t.clone()));
    }

    let prev_btn = button(
        container(svg(icons::handle(icons::PREV)).width(13).height(13))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(24.0))
    .height(Length::Fixed(24.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false))
    .on_press(Message::PlayPrev);

    let play_btn = button(
        container(
            svg(icons::handle(if is_playing {
                icons::PAUSE_DARK
            } else {
                icons::PLAY_DARK
            }))
            .width(14)
            .height(14),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(30.0))
    .height(Length::Fixed(30.0))
    .padding(0)
    .style(theme::white_cta_btn(999.0))
    .on_press(Message::TogglePlay);

    let next_btn = button(
        container(svg(icons::handle(icons::NEXT)).width(13).height(13))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(24.0))
    .height(Length::Fixed(24.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false))
    .on_press(Message::PlayNext);

    let sep = container(Space::new())
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(14.0))
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                1.0, 1.0, 1.0, 0.14,
            ))),
            ..Default::default()
        });

    let vol_down_btn = button(
        container(text("−").size(13).color(TEXT_PRIMARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(22.0))
    .height(Length::Fixed(22.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false))
    .on_press(Message::AdjustVolume(-0.1));

    let vol_up_btn = button(
        container(text("+").size(13).color(TEXT_PRIMARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(22.0))
    .height(Length::Fixed(22.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false))
    .on_press(Message::AdjustVolume(0.1));

    let close_btn = button(
        container(text("×").size(13).color(TEXT_MUTED))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(20.0))
    .height(Length::Fixed(20.0))
    .padding(0)
    .style(theme::ghost_btn(999.0, false))
    .on_press(Message::CloseMiniPlayer);

    let fg = container(
        row![
            cover_btn,
            title_drag,
            row![like_btn, prev_btn, play_btn, next_btn, sep, vol_down_btn, vol_up_btn, close_btn]
                .spacing(3)
                .align_y(Alignment::Center),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([0, 10]);

    let bg = Canvas::new(MiniProgressBg { ratio })
        .width(Length::Fill)
        .height(Length::Fill);

    container(stack![bg, fg])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.070, 0.074, 0.086, 0.96,
            ))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
                width: 1.0,
                radius: Radius::from(15.0),
            },
            ..Default::default()
        })
        .into()
}
