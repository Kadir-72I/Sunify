use iced::border::Radius;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const BG_BASE: Color = Color::from_rgb(0.043, 0.047, 0.063); // #0B0C10
pub const TEXT_PRIMARY: Color = Color::WHITE;
pub const TEXT_MUTED: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.58);
pub const TEXT_DIM: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.36);

pub fn glass_surface(alpha: f32, border_alpha: f32, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, alpha))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, border_alpha),
            width: 1.0,
            radius: Radius::from(radius),
        },
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn dark_glass_surface(alpha: f32, border_alpha: f32, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.078, 0.078, 0.102, alpha,
        ))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, border_alpha),
            width: 1.0,
            radius: Radius::from(radius),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.44),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 30.0,
        },
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn glass_panel_style(_theme: &Theme) -> container::Style {
    dark_glass_surface(0.72, 0.08, 16.0)
}

pub fn glass_pill_style(_theme: &Theme) -> container::Style {
    dark_glass_surface(0.72, 0.09, 999.0)
}

pub fn utility_pill_style(_theme: &Theme) -> container::Style {
    glass_surface(0.06, 0.08, 12.0)
}

pub fn sys_gradient_card(c1: Color, c2: Color, radius: f32) -> container::Style {
    use iced::gradient::{Gradient, Linear};
    use iced::Radians;
    let grad = Linear::new(Radians(2.35))
        .add_stop(0.0, c1)
        .add_stop(1.0, c2);
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(grad))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            width: 1.0,
            radius: Radius::from(radius),
        },
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn ghost_btn(radius: f32, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let alpha = match (active, status) {
            (true, _) => 0.16,
            (false, button::Status::Hovered) => 0.11,
            (false, button::Status::Pressed) => 0.15,
            _ => 0.0,
        };
        button::Style {
            background: if alpha > 0.0 {
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, alpha)))
            } else {
                None
            },
            text_color: if active { TEXT_PRIMARY } else { TEXT_MUTED },
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        }
    }
}

pub fn glass_btn(radius: f32, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        if active {
            let bg = match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.92),
                _ => Color::WHITE,
            };
            return button::Style {
                background: Some(Background::Color(bg)),
                text_color: BG_BASE,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: Radius::from(radius),
                },
                ..Default::default()
            };
        }
        let alpha = match status {
            button::Status::Hovered => 0.14,
            button::Status::Pressed => 0.18,
            _ => 0.075,
        };
        button::Style {
            background: Some(Background::Color(Color::from_rgba(
                0.08, 0.08, 0.105,
                0.68 + alpha,
            ))),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
                width: 1.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        }
    }
}

pub fn white_cta_btn(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.90),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.80),
            _ => Color::WHITE,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: BG_BASE,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        }
    }
}

pub fn track_row_btn(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let alpha = match (is_playing, status) {
            (true, button::Status::Hovered) => 0.14,
            (true, _) => 0.10,
            (false, button::Status::Hovered) => 0.075,
            (false, button::Status::Pressed) => 0.11,
            _ => 0.0,
        };
        button::Style {
            background: if alpha > 0.0 {
                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, alpha)))
            } else {
                None
            },
            text_color: TEXT_PRIMARY,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn glass_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_alpha = match status {
        text_input::Status::Focused { .. } => 0.28,
        text_input::Status::Hovered => 0.16,
        _ => 0.09,
    };
    text_input::Style {
        background: Background::Color(Color::from_rgba(0.078, 0.078, 0.102, 0.72)),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, border_alpha),
            width: 1.0,
            radius: Radius::from(12.0),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color::from_rgba(0.23, 0.51, 0.96, 0.35),
    }
}

pub fn hidden_v_scroll() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(iced::widget::scrollable::Scrollbar::hidden())
}

pub fn hidden_h_scroll() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Horizontal(iced::widget::scrollable::Scrollbar::hidden())
}
