use crate::components::cover::{circular_avatar, cover_box, LruImageCache};
use crate::icons;
use crate::message::{Message, PlayPool};
use crate::models::{
    fmt_listeners, fmt_time, split_artists, RemotePlaylist, Route, SearchArtist, SearchFilter,
    Track,
};
use crate::theme::{self, BG_BASE, TEXT_DIM, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, mouse_area, row, scrollable, svg, text, text_input, Space,
};
use iced::{mouse, Alignment, Background, Border, Color, Element, Length};

pub const SPOTLIGHT_INPUT_ID: &str = "spotlight_search_input";

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    query: &str,
    loading: bool,
    filter: SearchFilter,
    results: &[Track],
    artists: &[SearchArtist],
    playlists: &[RemotePlaylist],
    history: &[Track],
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let input = text_input("Şarkı, sanatçı veya playlist ara...", query)
        .id(iced::widget::Id::new(SPOTLIGHT_INPUT_ID))
        .on_input(Message::SpotlightQueryChanged)
        .padding([11, 14])
        .size(14.5)
        .style(theme::glass_input_style);

    let search_bar = container(
        row![
            svg(icons::handle(icons::SEARCH)).width(17).height(17),
            input,
            button(
                container(svg(icons::handle(icons::WIN_CLOSE)).width(14).height(14))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .padding(0)
            .style(theme::ghost_btn(8.0, false))
            .on_press(Message::CloseSpotlight),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([4, 12])
    .style(|_| theme::dark_glass_surface(0.92, 0.14, 14.0));

    let showing_history = query.trim().is_empty();

    let filter_pill = |label: &'static str, f: SearchFilter| {
        let active = filter == f;
        button(
            text(label)
                .size(12)
                .color(if active { BG_BASE } else { TEXT_PRIMARY }),
        )
        .padding([5, 13])
        .style(theme::glass_btn(999.0, active))
        .on_press(Message::SetSearchFilter(f))
    };

    let filters_row: Element<'a, Message> = if !showing_history {
        row![
            filter_pill("Tümü", SearchFilter::All),
            filter_pill("Şarkılar", SearchFilter::Tracks),
            filter_pill("Sanatçılar", SearchFilter::Artists),
            filter_pill("Playlistler", SearchFilter::Playlists),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        Space::new().height(0).into()
    };

    let heading_str = if showing_history {
        "Son aramalar".to_string()
    } else {
        format!("\"{}\" sonuçları", query.trim())
    };

    let mut card_head = row![
        text(heading_str).size(12.5).color(TEXT_MUTED),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);

    if showing_history && !history.is_empty() {
        card_head = card_head.push(
            button(text("Temizle").size(12).color(TEXT_MUTED))
                .padding([3, 8])
                .style(theme::ghost_btn(8.0, false))
                .on_press(Message::ClearSearchHistory),
        );
    }

    let mut list_col = column![].spacing(6);
    if loading {
        list_col = list_col.push(
            container(text("Aranıyor...").size(13).color(TEXT_MUTED)).padding([10, 6]),
        );
    } else if showing_history {
        if history.is_empty() {
            list_col = list_col.push(
                container(text("Henüz arama geçmişi yok.").size(13).color(TEXT_DIM))
                    .padding([10, 6]),
            );
        } else {
            for (idx, t) in history.iter().enumerate() {
                list_col = list_col.push(spot_row(t, idx, true, img_cache));
            }
        }
    } else {
        let q_lower = query.trim().to_lowercase();

        // EN İYİ EŞLEŞEN SONUÇ hero card (shown in Tümü mode when we have results)
        if filter == SearchFilter::All {
            if let Some(hero) = build_top_match_card(&q_lower, results, artists, playlists, img_cache)
            {
                list_col = list_col.push(hero);
                list_col = list_col.push(Space::new().height(4));
            }
        }

        let show_artists = matches!(filter, SearchFilter::All | SearchFilter::Artists);
        let show_tracks = matches!(filter, SearchFilter::All | SearchFilter::Tracks);
        let show_playlists = matches!(filter, SearchFilter::All | SearchFilter::Playlists);

        let mut any_shown = false;

        if show_artists && !artists.is_empty() {
            any_shown = true;
            if filter == SearchFilter::All {
                list_col = list_col.push(
                    text("Sanatçılar")
                        .size(12)
                        .color(TEXT_MUTED),
                );
            }
            let lim = if filter == SearchFilter::All { 3 } else { artists.len() };
            for a in artists.iter().take(lim) {
                list_col = list_col.push(artist_row(a, img_cache));
            }
        }

        if show_tracks && !results.is_empty() {
            any_shown = true;
            if filter == SearchFilter::All {
                list_col = list_col.push(
                    text("Şarkılar")
                        .size(12)
                        .color(TEXT_MUTED),
                );
            }
            let lim = if filter == SearchFilter::All { 6 } else { results.len() };
            for (idx, t) in results.iter().take(lim).enumerate() {
                list_col = list_col.push(spot_row(t, idx, false, img_cache));
            }
        }

        if show_playlists && !playlists.is_empty() {
            any_shown = true;
            if filter == SearchFilter::All {
                list_col = list_col.push(
                    text("Playlistler (YouTube & Spotify)")
                        .size(12)
                        .color(TEXT_MUTED),
                );
            }
            let lim = if filter == SearchFilter::All { 4 } else { playlists.len() };
            for pl in playlists.iter().take(lim) {
                list_col = list_col.push(playlist_row(pl, img_cache));
            }
        }

        if !any_shown {
            list_col = list_col.push(
                container(text("Sonuç bulunamadı.").size(13).color(TEXT_DIM)).padding([10, 6]),
            );
        }
    }

    let results_card = container(
        column![
            card_head,
            filters_row,
            scrollable(list_col)
                .direction(theme::hidden_v_scroll())
                .width(Length::Fill)
                .height(Length::Shrink),
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .max_height(520.0)
    .padding(14)
    .style(|_| theme::dark_glass_surface(0.94, 0.14, 16.0));

    let modal_box = mouse_area(
        column![search_bar, results_card]
            .spacing(10)
            .width(Length::Fixed(620.0)),
    )
    .on_press(Message::DismissToast);

    let backdrop = mouse_area(
        container(modal_box)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([58, 16])
            .align_x(Alignment::Center)
            .align_y(Alignment::Start)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.58))),
                ..Default::default()
            }),
    )
    .on_press(Message::CloseSpotlight);

    backdrop.into()
}

fn match_score(q_lower: &str, text: &str) -> u32 {
    let t = text.trim().to_lowercase();
    if t == q_lower {
        100
    } else if t.starts_with(q_lower) {
        80
    } else if t.contains(q_lower) {
        60
    } else {
        let mut hits = 0u32;
        for w in q_lower.split_whitespace() {
            if !w.is_empty() && t.contains(w) {
                hits += 15;
            }
        }
        hits.min(50)
    }
}

fn build_top_match_card<'a>(
    q_lower: &str,
    tracks: &[Track],
    artists: &[SearchArtist],
    playlists: &[RemotePlaylist],
    img_cache: &LruImageCache,
) -> Option<Element<'a, Message>> {
    let best_artist = artists
        .first()
        .map(|a| (match_score(q_lower, &a.name) + 8, a));
    let best_track = tracks
        .first()
        .map(|t| (match_score(q_lower, &format!("{} {}", t.artist, t.title)), t));
    let best_pl = playlists
        .first()
        .map(|p| (match_score(q_lower, &p.title), p));

    let a_sc = best_artist.map(|(s, _)| s).unwrap_or(0);
    let t_sc = best_track.map(|(s, _)| s).unwrap_or(0);
    let p_sc = best_pl.map(|(s, _)| s).unwrap_or(0);

    if a_sc == 0 && t_sc == 0 && p_sc == 0 {
        return None;
    }

    let badge_tag = container(
        text("EN İYİ EŞLEŞEN SONUÇ")
            .size(10)
            .color(Color::from_rgb(0.980, 0.800, 0.082)),
    )
    .padding([2, 8])
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            0.980, 0.800, 0.082, 0.14,
        ))),
        border: Border {
            color: Color::from_rgba(0.980, 0.800, 0.082, 0.32),
            width: 1.0,
            radius: Radius::from(999.0),
        },
        ..Default::default()
    });

    let (visual, title, subtitle, kind_label, cta_label, msg): (
        Element<'a, Message>,
        String,
        String,
        &'static str,
        &'static str,
        Message,
    ) = if a_sc >= t_sc && a_sc >= p_sc {
        let a = best_artist?.1;
        let sub = if a.fans > 0 {
            format!("Aylık {} dinleyici", fmt_listeners(a.fans))
        } else {
            "Doğrulanmış Sanatçı".to_string()
        };
        (
            circular_avatar(img_cache, &a.avatar, 68.0),
            a.name.clone(),
            sub,
            "Sanatçı",
            "Profile Git",
            Message::Navigate(Route::Artist(a.name.clone())),
        )
    } else if t_sc >= p_sc {
        let t = best_track?.1;
        (
            cover_box(img_cache, &t.thumbnail, 68.0, 12.0),
            t.title.clone(),
            format!("{} • {}", t.artist, fmt_time(t.duration)),
            "Şarkı",
            "Çal",
            Message::PlayPoolTrack(PlayPool::SpotlightResults, 0),
        )
    } else {
        let p = best_pl?.1;
        (
            cover_box(img_cache, &p.cover, 68.0, 12.0),
            p.title.clone(),
            format!("{} • {} parça", p.author, p.track_count),
            "Playlist",
            "Aç",
            Message::OpenRemotePlaylist(p.clone()),
        )
    };

    let card = container(
        column![
            badge_tag,
            row![
                visual,
                column![
                    text(title).size(18).color(TEXT_PRIMARY),
                    row![
                        container(text(kind_label).size(10.5).color(TEXT_PRIMARY))
                            .padding([2, 8])
                            .style(|_| theme::glass_surface(0.10, 0.12, 999.0)),
                        text(subtitle).size(12.5).color(TEXT_MUTED),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .width(Length::Fill),
                button(text(cta_label).size(12.5).color(BG_BASE))
                    .padding([8, 16])
                    .style(theme::white_cta_btn(999.0))
                    .on_press(msg.clone()),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.065))),
        border: Border {
            color: Color::from_rgba(0.980, 0.800, 0.082, 0.28),
            width: 1.0,
            radius: Radius::from(14.0),
        },
        ..Default::default()
    });

    Some(
        mouse_area(card)
            .on_press(msg)
            .interaction(mouse::Interaction::Pointer)
            .into(),
    )
}

fn artist_row<'a>(a: &SearchArtist, img_cache: &LruImageCache) -> Element<'a, Message> {
    let sub = if a.fans > 0 {
        format!("Sanatçı • {} dinleyici", fmt_listeners(a.fans))
    } else {
        "Sanatçı".to_string()
    };
    button(
        row![
            circular_avatar(img_cache, &a.avatar, 42.0),
            column![
                text(a.name.clone()).size(13.5).color(TEXT_PRIMARY),
                text(sub).size(11.5).color(TEXT_MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            container(text("Sanatçı").size(11).color(TEXT_MUTED))
                .padding([3, 8])
                .style(|_| theme::glass_surface(0.07, 0.08, 999.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 8])
    .style(theme::track_row_btn(false))
    .on_press(Message::Navigate(Route::Artist(a.name.clone())))
    .into()
}

fn playlist_row<'a>(pl: &RemotePlaylist, img_cache: &LruImageCache) -> Element<'a, Message> {
    let sub = if pl.track_count > 0 {
        format!("{} • {} parça", pl.author, pl.track_count)
    } else {
        pl.author.clone()
    };
    button(
        row![
            cover_box(img_cache, &pl.cover, 42.0, 8.0),
            column![
                text(pl.title.clone()).size(13.5).color(TEXT_PRIMARY),
                text(sub).size(11.5).color(TEXT_MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            container(text(pl.source.clone()).size(10.5).color(TEXT_MUTED))
                .padding([3, 8])
                .style(|_| theme::glass_surface(0.07, 0.08, 999.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 8])
    .style(theme::track_row_btn(false))
    .on_press(Message::OpenRemotePlaylist(pl.clone()))
    .into()
}

fn spot_row<'a>(
    t: &Track,
    idx: usize,
    is_history: bool,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let first_artist = split_artists(&t.artist)
        .into_iter()
        .next()
        .unwrap_or_else(|| "Sanatçı".to_string());

    let artist_link = mouse_area(text(t.artist.clone()).size(11.5).color(TEXT_MUTED))
        .on_press(Message::Navigate(Route::Artist(first_artist)))
        .interaction(mouse::Interaction::Pointer);

    let badge = container(text("Şarkı").size(11).color(TEXT_MUTED))
        .padding([3, 8])
        .style(|_| theme::glass_surface(0.07, 0.08, 999.0));

    let mut row_items = row![
        cover_box(img_cache, &t.thumbnail, 40.0, 8.0),
        column![
            text(t.title.clone()).size(13.5).color(TEXT_PRIMARY),
            artist_link,
        ]
        .spacing(2)
        .width(Length::Fill),
        badge,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if is_history {
        row_items = row_items.push(
            button(
                container(svg(icons::handle(icons::WIN_CLOSE)).width(13).height(13))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .padding(0)
            .style(theme::ghost_btn(8.0, false))
            .on_press(Message::RemoveSearchHistory(idx)),
        );
    } else {
        row_items = row_items.push(text(fmt_time(t.duration)).size(12).color(TEXT_MUTED));
        row_items = row_items.push(
            button(
                container(svg(icons::handle(icons::MORE_DOTS)).width(14).height(14))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .padding(0)
            .style(theme::ghost_btn(8.0, false))
            .on_press(Message::OpenContextMenu(t.clone(), None)),
        );
    }

    let pool_kind = if is_history {
        PlayPool::SpotlightHistory
    } else {
        PlayPool::SpotlightResults
    };
    button(row_items)
        .width(Length::Fill)
        .padding([7, 8])
        .style(theme::track_row_btn(false))
        .on_press(Message::PlayPoolTrack(pool_kind, idx))
        .into()
}
