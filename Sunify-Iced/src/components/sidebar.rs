use crate::colors::AmbientPalette;
use crate::icons;
use crate::message::Message;
use crate::models::Route;
use crate::theme;
use iced::widget::{button, column, container, svg, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

pub fn view<'a>(
    active_route: &Route,
    spotlight_open: bool,
    palette: AmbientPalette,
) -> Element<'a, Message> {
    let brand_btn = button(
        container(
            svg(icons::handle(icons::SUNIFY_LOGO_YELLOW))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(42.0))
    .height(Length::Fixed(42.0))
    .padding(0)
    .style(theme::ghost_btn(12.0, false))
    .on_press(Message::Navigate(Route::Home));

    let home_active = *active_route == Route::Home && !spotlight_open;
    let lib_active = matches!(active_route, Route::Library | Route::Playlist(_)) && !spotlight_open;

    let nav_btn = |icon_bytes: &'static [u8], active: bool, msg: Message| {
        button(
            container(
                svg(icons::handle(icon_bytes))
                    .width(Length::Fixed(19.0))
                    .height(Length::Fixed(19.0)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .width(Length::Fixed(42.0))
        .height(Length::Fixed(42.0))
        .padding(0)
        .style(theme::ghost_btn(12.0, active))
        .on_press(msg)
    };

    let content = column![
        brand_btn,
        Space::new().height(16),
        nav_btn(icons::HOME, home_active, Message::Navigate(Route::Home)),
        nav_btn(icons::SEARCH, spotlight_open, Message::OpenSpotlight),
        nav_btn(icons::LIBRARY, lib_active, Message::Navigate(Route::Library)),
        Space::new().height(Length::Fill),
        nav_btn(icons::SETTINGS, false, Message::OpenSettings),
    ]
    .align_x(Alignment::Center)
    .spacing(8)
    .padding([12, 0]);

    container(content)
        .width(Length::Fixed(64.0))
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.tinted_glass(
                0.043, 0.047, 0.063, 0.14, 0.55,
            ))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.06),
                width: 1.0,
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
