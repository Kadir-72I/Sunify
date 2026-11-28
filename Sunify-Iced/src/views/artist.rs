use crate::components::cover::{circular_avatar, cover_box, explicit_badge, LruImageCache};
use crate::icons;
use crate::message::{Message, PlayPool};
use crate::models::{fmt_listeners, fmt_time, split_artists, ArtistProfile, Route, Track};
use crate::theme::{self, BG_BASE, TEXT_MUTED, TEXT_PRIMARY};
use iced::widget::{button, column, container, mouse_area, row, scrollable, svg, text, Space};
use iced::{mouse, Alignment, Color, Element, Length};
use std::collections::HashSet;

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    artist_name: &str,
    loading: bool,
    profile: Option<&ArtistProfile>,
    show_all: bool,
    followed: &HashSet<String>,
    current_track: Option<&Track>,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let display_name = profile
        .map(|p| p.name.clone())
        .unwrap_or_else(|| artist_name.to_string());
    let avatar_url = profile.map(|p| p.avatar.as_str()).unwrap_or("");
    let tracks = profile.map(|p| p.tracks.as_slice()).unwrap_or(&[]);
    let releases = profile.map(|p| p.releases.as_slice()).unwrap_or(&[]);

    let stats_text = if loading && profile.is_none() {
        "Sanatçı bilgileri yükleniyor...".to_string()
    } else if let Some(p) = profile {
        if p.fans > 0 {
            format!("Aylık {} dinleyici", fmt_listeners(p.fans))
        } else {
            format!("{} popüler parça", p.tracks.len())
        }
    } else {
        "Sanatçı profili".to_string()
    };

    let is_followed = followed.contains(&artist_name.to_lowercase());
    let pool_id = PlayPool::Artist(artist_name.to_string());

    let mut play_btn = button(
        row![
            svg(icons::handle(icons::PLAY_DARK)).width(13).height(13),
            text("Çal").size(13).color(BG_BASE),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([8, 18])
    .style(theme::white_cta_btn(999.0));
    if !tracks.is_empty() {
        play_btn = play_btn.on_press(Message::PlayAllPool(pool_id.clone(), false));
    }

    let mut shuffle_btn = button(
        container(svg(icons::handle(icons::SHUFFLE)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(36.0))
    .padding(0)
    .style(theme::glass_btn(999.0, false));
    if !tracks.is_empty() {
        shuffle_btn = shuffle_btn.on_press(Message::PlayAllPool(pool_id.clone(), true));
    }

    let follow_btn = button(
        container(
            svg(icons::handle(if is_followed {
                icons::HEART_FILLED
            } else {
                icons::PLUS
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
    .style(theme::glass_btn(999.0, is_followed))
    .on_press(Message::ToggleFollowArtist(artist_name.to_string()));

    let share_btn = button(
        container(svg(icons::handle(icons::SHARE)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(36.0))
    .padding(0)
    .style(theme::glass_btn(999.0, false))
    .on_press(Message::DismissToast);

    let hero = row![
        circular_avatar(img_cache, avatar_url, 116.0),
        column![
            row![
                text(display_name).size(32).color(TEXT_PRIMARY),
                svg(icons::handle(icons::VERIFIED_BADGE))
                    .width(20)
                    .height(20),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(stats_text).size(13.5).color(TEXT_MUTED),
            Space::new().height(4),
            row![play_btn, shuffle_btn, follow_btn, share_btn]
                .spacing(8)
                .align_y(Alignment::Center),
        ]
        .spacing(6),
    ]
    .spacing(22)
    .align_y(Alignment::Center);

    let mut pop_header = row![
        text("Popüler Şarkılar").size(19).color(TEXT_PRIMARY),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);

    if tracks.len() > 5 {
        pop_header = pop_header.push(
            button(
                text(if show_all {
                    "Daha az göster"
                } else {
                    "Tümünü göster"
                })
                .size(12.5)
                .color(TEXT_MUTED),
            )
            .padding([4, 10])
            .style(theme::ghost_btn(8.0, false))
            .on_press(Message::ToggleArtistShowAll),
        );
    }

    let limit = if show_all {
        tracks.len()
    } else {
        5.min(tracks.len())
    };
    let mut pop_col = column![].spacing(4);
    if loading && tracks.is_empty() {
        pop_col = pop_col.push(text("Popüler şarkılar yükleniyor...").size(13).color(TEXT_MUTED));
    } else if tracks.is_empty() {
        pop_col = pop_col.push(text("Bu sanatçı için parça bulunamadı.").size(13).color(TEXT_MUTED));
    } else {
        for (idx, t) in tracks.iter().take(limit).enumerate() {
            let is_playing = current_track
                .map(|ct| ct.key() == t.key())
                .unwrap_or(false);
            let title_color = if is_playing {
                Color::from_rgb(0.980, 0.800, 0.082)
            } else {
                TEXT_PRIMARY
            };

            let parsed_artists = split_artists(&t.artist);
            let mut sub_row = row![].spacing(5).align_y(Alignment::Center);
            if t.explicit {
                sub_row = sub_row.push(explicit_badge());
            }
            for (ai, art) in parsed_artists.iter().take(3).enumerate() {
                let label = if ai < 2 && parsed_artists.len() > ai + 1 {
                    format!("{art},")
                } else {
                    art.clone()
                };
                sub_row = sub_row.push(
                    mouse_area(text(label).size(11.5).color(TEXT_MUTED))
                        .on_press(Message::Navigate(Route::Artist(art.clone())))
                        .interaction(mouse::Interaction::Pointer),
                );
            }

            let more_btn = button(
                container(svg(icons::handle(icons::MORE_DOTS)).width(14).height(14))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(theme::ghost_btn(8.0, false))
            .on_press(Message::OpenContextMenu(t.clone(), None));

            pop_col = pop_col.push(
                button(
                    row![
                        cover_box(img_cache, &t.thumbnail, 44.0, 8.0),
                        column![
                            text(t.title.clone()).size(13.5).color(title_color),
                            sub_row,
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        text(fmt_time(t.duration)).size(12.5).color(TEXT_MUTED),
                        more_btn,
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(theme::track_row_btn(is_playing))
                .on_press(Message::PlayPoolTrack(pool_id.clone(), idx)),
            );
        }
    }

    let mut rel_row = row![].spacing(14);
    if !releases.is_empty() {
        for r in releases {
            let query = format!("{} {}", artist_name, r.title);
            let sub = if r.year.is_empty() {
                r.kind.clone()
            } else {
                format!("{} • {}", r.kind, r.year)
            };
            rel_row = rel_row.push(
                button(
                    column![
                        cover_box(img_cache, &r.cover, 148.0, 12.0),
                        text(r.title.clone()).size(13).color(TEXT_PRIMARY),
                        text(sub).size(11.5).color(TEXT_MUTED),
                    ]
                    .spacing(6)
                    .width(Length::Fixed(148.0)),
                )
                .padding(6)
                .style(theme::ghost_btn(12.0, false))
                .on_press(Message::SearchAndPlayRelease(query)),
            );
        }
    } else {
        for (idx, t) in tracks.iter().take(10).enumerate() {
            rel_row = rel_row.push(
                button(
                    column![
                        cover_box(img_cache, &t.thumbnail, 148.0, 12.0),
                        text(t.title.clone()).size(13).color(TEXT_PRIMARY),
                        text("Single").size(11.5).color(TEXT_MUTED),
                    ]
                    .spacing(6)
                    .width(Length::Fixed(148.0)),
                )
                .padding(6)
                .style(theme::ghost_btn(12.0, false))
                .on_press(Message::PlayPoolTrack(pool_id.clone(), idx)),
            );
        }
    }

    let body = column![
        hero,
        Space::new().height(6),
        pop_header,
        pop_col,
        Space::new().height(8),
        text("Single'lar & Albümler").size(19).color(TEXT_PRIMARY),
        scrollable(rel_row).direction(theme::hidden_h_scroll()),
        Space::new().height(110),
    ]
    .spacing(12)
    .padding([8, 24]);

    scrollable(body)
        .direction(theme::hidden_v_scroll())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
