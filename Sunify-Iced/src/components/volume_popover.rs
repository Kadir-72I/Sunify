use crate::icons;
use crate::message::Message;
use iced::border::Radius;
use iced::widget::canvas::{self, Canvas, Geometry, Path};
use iced::widget::{container, mouse_area, stack, svg, text};
use iced::{mouse, Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

struct VolSliderProgram {
    volume: f32,
}

#[derive(Default)]
struct VolDragState {
    dragging: bool,
}

impl canvas::Program<Message> for VolSliderProgram {
    type State = VolDragState;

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
                    let v = 1.0 - (pos.y / bounds.height.max(1.0)).clamp(0.0, 1.0);
                    return Some(canvas::Action::publish(Message::SetVolume(v)));
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging {
                    if let Some(pos) = cursor.position_in(bounds) {
                        let v = 1.0 - (pos.y / bounds.height.max(1.0)).clamp(0.0, 1.0);
                        return Some(canvas::Action::publish(Message::SetVolume(v)));
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.is_over(bounds) {
                    let dy = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => *y * 0.05,
                        mouse::ScrollDelta::Pixels { y, .. } => *y / 240.0,
                    };
                    return Some(canvas::Action::publish(Message::AdjustVolume(dy)));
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
        let v = self.volume.clamp(0.0, 1.0);
        let fill_h = bounds.height * v;
        if fill_h > 1.0 {
            let y = bounds.height - fill_h;
            let rect = Path::rounded_rectangle(
                Point::new(0.0, y),
                Size::new(bounds.width, fill_h),
                Radius::from(16.0),
            );
            frame.fill(&rect, Color::from_rgba(0.95, 0.96, 0.98, 0.88));
        }
        vec![frame.into_geometry()]
    }
}

pub fn view<'a>(volume: f32, muted: bool) -> Element<'a, Message> {
    let eff = if muted { 0.0 } else { volume.clamp(0.0, 1.0) };
    let pct = (eff * 100.0).round() as u32;
    let icon_bytes = if muted || eff <= 0.01 {
        icons::VOLUME_MUTED
    } else {
        icons::VOLUME_HIGH
    };

    let bg_canvas = Canvas::new(VolSliderProgram { volume: eff })
        .width(Length::Fill)
        .height(Length::Fill);

    let pct_color = if eff > 0.22 {
        Color::from_rgb(0.06, 0.07, 0.09)
    } else {
        Color::WHITE
    };

    let top_icon = mouse_area(
        container(svg(icons::handle(icon_bytes)).width(16).height(16))
            .width(Length::Fill)
            .padding([12, 0])
            .align_x(Alignment::Center),
    )
    .on_press(Message::ToggleMute);

    let overlay_content = iced::widget::column![
        top_icon,
        iced::widget::Space::new().height(Length::Fill),
        container(text(format!("{pct}%")).size(12).color(pct_color))
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 12.0,
                left: 0.0,
            })
            .align_x(Alignment::Center),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    container(stack![bg_canvas, overlay_content])
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(155.0))
        .clip(true)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(0.08, 0.085, 0.11, 0.86))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        })
        .into()
}
