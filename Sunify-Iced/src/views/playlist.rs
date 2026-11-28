use crate::components::cover::{collage_cover_box, cover_box, explicit_badge, system_cover_box, LruImageCache};
use crate::icons;
use crate::message::{Message, PlayPool};
use crate::models::{fmt_time, split_artists, Playlist, Route, SystemCollection, Track};
use crate::theme::{self, BG_BASE, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::{button, column, container, mouse_area, row, scrollable, svg, text, text_input, Space};
use iced::{mouse, Alignment, Border, Color, Element, Length};
use std::collections::HashSet;

pub fn resolve_playlist_tracks<'a>(
    playlist_id: &str,
    liked: &'a [Track],
    cached: &'a [Track],
    device: &'a [Track],
    playlists: &'a [Playlist],
    daily_mixes: &'a [Playlist],
) -> Option<(String, String, Option<SystemCollection>, &'a [Track])> {
    if playlist_id == SystemCollection::Liked.id() {
        Some((
            "Beğenilen Şarkılar".to_string(),
            "Kişisel Koleksiyon".to_string(),
            Some(SystemCollection::Liked),
            liked,
        ))
    } else if playlist_id == SystemCollection::Cached.id() {
        Some((
            "Cached songs".to_string(),
            "Downloads / Sunify".to_string(),
            Some(SystemCollection::Cached),
            cached,
        ))
    } else if playlist_id == SystemCollection::Device.id() {
        Some((
            "On this device".to_string(),
            "Cihazdaki Müzikler".to_string(),
            Some(SystemCollection::Device),
            device,
        ))
    } else if let Some(mix) = daily_mixes.iter().find(|p| p.id == playlist_id) {
        Some((
            mix.name.clone(),
            mix.author
                .clone()
                .unwrap_or_else(|| "Sunify Günlük Mix".to_string()),
            None,
            mix.tracks.as_slice(),
        ))
    } else {
        playlists.iter().find(|p| p.id == playlist_id).map(|pl| {
            (
                pl.name.clone(),
                pl.author.clone().unwrap_or_else(|| "Sunify".to_string()),
                None,
                pl.tracks.as_slice(),
            )
        })
    }
}

pub fn build_visible_indices(raw_tracks: &[Track], search_q: &str, sort_asc: bool) -> Vec<usize> {
    let q = search_q.trim().to_lowercase();
    let mut visible: Vec<usize> = raw_tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            q.is_empty()
                || t.title.to_lowercase().contains(&q)
                || t.artist.to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect();

    if !sort_asc {
        visible.sort_by(|&a, &b| {
            raw_tracks[b]
                .title
                .to_lowercase()
                .cmp(&raw_tracks[a].title.to_lowercase())
        });
    }
    visible
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    playlist_id: &str,
    liked: &[Track],
    cached: &[Track],
    device: &[Track],
    playlists: &[Playlist],
    daily_mixes: &[Playlist],
    search_q: &str,
    sort_asc: bool,
    current_track: Option<&Track>,
    is_remote_unsaved: bool,
    downloaded_keys: &HashSet<String>,
    downloading_keys: &HashSet<String>,
    anim_phase: f32,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let Some((title, author, sys_kind, raw_tracks)) =
        resolve_playlist_tracks(playlist_id, liked, cached, device, playlists, daily_mixes)
    else {
        return container(text("Çalma listesi bulunamadı.").size(15).color(TEXT_MUTED))
            .padding(32)
            .into();
    };

    let collage: Vec<String> = raw_tracks
        .iter()
        .take(4)
        .filter_map(|t| (!t.thumbnail.is_empty()).then_some(t.thumbnail.clone()))
        .collect();

    let cover = if let Some(s) = sys_kind {
        system_cover_box(s, 176.0, 14.0)
    } else {
        collage_cover_box(img_cache, &collage, 176.0, 14.0)
    };

    let total_sec: f64 = raw_tracks.iter().map(|t| t.duration.max(0.0)).sum();
    let total_mins = (total_sec / 60.0).round() as u64;
    let hrs = total_mins / 60;
    let mins = total_mins % 60;
    let dur_part = if total_sec > 0.0 {
        if hrs > 0 {
            format!(" • {hrs} sa {mins} dk")
        } else {
            format!(" • {mins} dk")
        }
    } else {
        String::new()
    };

    let stats_pill = container(
        row![
            svg(icons::handle(icons::MUSIC_NOTE)).width(13).height(13),
            text(format!("{} parça{dur_part}", raw_tracks.len()))
                .size(12)
                .color(TEXT_PRIMARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 11])
    .style(theme::glass_pill_style);

    let pl_pool = PlayPool::Playlist(playlist_id.to_string());
    let mut play_all_btn = button(
        row![
            svg(icons::handle(icons::PLAY_DARK)).width(13).height(13),
            text("Tümünü çal").size(13).color(BG_BASE),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([9, 18])
    .style(theme::white_cta_btn(999.0));
    if !raw_tracks.is_empty() {
        play_all_btn = play_all_btn.on_press(Message::PlayAllPool(pl_pool.clone(), false));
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
    if !raw_tracks.is_empty() {
        shuffle_btn = shuffle_btn.on_press(Message::PlayAllPool(pl_pool.clone(), true));
    }

    let search_input = text_input("Listede ara...", search_q)
        .on_input(Message::SetPlaylistSearch)
        .padding([7, 12])
        .size(12.5)
        .width(Length::Fixed(185.0))
        .style(theme::glass_input_style);

    let add_queue_btn = button(
        row![
            svg(icons::handle(icons::PLUS)).width(13).height(13),
            text("Sıraya ekle").size(12.5).color(TEXT_PRIMARY),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([7, 12])
    .style(theme::glass_btn(999.0, false))
    .on_press(Message::AddPlaylistToQueue(playlist_id.to_string()));

    let sort_btn = button(
        container(svg(icons::handle(icons::SORT)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(theme::glass_btn(999.0, !sort_asc))
    .on_press(Message::TogglePlaylistSort);

    let any_downloading = raw_tracks.iter().any(|t| downloading_keys.contains(&t.key()));
    let any_downloaded = raw_tracks.iter().any(|t| downloaded_keys.contains(&t.key()));

    let mut action_bar = row![play_all_btn, shuffle_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    if is_remote_unsaved {
        action_bar = action_bar.push(
            button(
                row![
                    svg(icons::handle(icons::BOOKMARK)).width(13).height(13),
                    text("Kitaplığa Kaydet").size(12.5).color(TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::glass_btn(999.0, false))
            .on_press(Message::SaveRemotePlaylist(playlist_id.to_string())),
        );
    }

    if !raw_tracks.is_empty() && sys_kind != Some(SystemCollection::Device) {
        let dl_label = if any_downloading {
            "İndiriliyor..."
        } else {
            "Tümünü İndir"
        };
        action_bar = action_bar.push(
            button(
                row![
                    svg(icons::handle(icons::DOWNLOAD)).width(13).height(13),
                    text(dl_label).size(12.5).color(if any_downloading {
                        Color::from_rgb(0.980, 0.800, 0.082)
                    } else {
                        TEXT_PRIMARY
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 13])
            .style(theme::glass_btn(999.0, any_downloading))
            .on_press(Message::DownloadPlaylist(playlist_id.to_string())),
        );
    }

    if any_downloaded {
        action_bar = action_bar.push(
            button(
                row![
                    svg(icons::handle(icons::TRASH)).width(13).height(13),
                    text("İndirilenleri Sil").size(12).color(TEXT_PRIMARY),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .style(theme::glass_btn(999.0, false))
            .on_press(Message::DeletePlaylistDownloads(playlist_id.to_string())),
        );
    }

    action_bar = action_bar
        .push(Space::new().width(Length::Fill))
        .push(search_input)
        .push(add_queue_btn)
        .push(sort_btn);

    if sys_kind.is_none() && !is_remote_unsaved && !playlist_id.starts_with("daily_mix_") {
        action_bar = action_bar.push(
            button(
                container(svg(icons::handle(icons::TRASH)).width(14).height(14))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .padding(0)
            .style(theme::glass_btn(999.0, false))
            .on_press(Message::DeletePlaylist(playlist_id.to_string())),
        );
    }

    let hero = row![
        cover,
        column![
            text(title).size(30).color(TEXT_PRIMARY),
            text(author).size(14).color(TEXT_MUTED),
            stats_pill,
            Space::new().height(4),
            action_bar,
        ]
        .spacing(8)
        .width(Length::Fill),
    ]
    .spacing(22)
    .align_y(Alignment::End);

    let visible = build_visible_indices(raw_tracks, search_q, sort_asc);
    let mut rows_col = column![].spacing(4);

    if visible.is_empty() {
        rows_col = rows_col.push(
            container(text("Bu listede parça bulunamadı.").size(13).color(TEXT_MUTED)).padding(14),
        );
    } else {
        for (disp_idx, orig_idx) in visible.into_iter().enumerate() {
            let t = &raw_tracks[orig_idx];
            let is_playing = current_track
                .map(|ct| ct.key() == t.key())
                .unwrap_or(false);
            let title_color = if is_playing {
                Color::from_rgb(0.980, 0.800, 0.082)
            } else {
                TEXT_PRIMARY
            };

            let first_artist = split_artists(&t.artist)
                .into_iter()
                .next()
                .unwrap_or_else(|| "Sanatçı".to_string());
            let artist_link = mouse_area(text(t.artist.clone()).size(11.5).color(TEXT_MUTED))
                .on_press(Message::Navigate(Route::Artist(first_artist)))
                .interaction(mouse::Interaction::Pointer);

            let remove_target = if sys_kind.is_none() || sys_kind == Some(SystemCollection::Liked) {
                Some(format!("{playlist_id}:{orig_idx}"))
            } else {
                None
            };

            let mut title_row = row![text(t.title.clone()).size(13.5).color(title_color)]
                .spacing(6)
                .align_y(Alignment::Center);
            if t.explicit {
                title_row = title_row.push(explicit_badge());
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
            .on_press(Message::OpenContextMenu(t.clone(), remove_target));

            let is_downloaded = downloaded_keys.contains(&t.key());
            let is_downloading = downloading_keys.contains(&t.key());

            let dl_status_el: Element<'a, Message> = if is_downloading {
                let pulse = 0.5 + 0.5 * (anim_phase * 5.0 + disp_idx as f32 * 0.6).sin();
                let sz = 8.0 + 3.0 * pulse;
                container(
                    container(Space::new())
                        .width(Length::Fixed(sz))
                        .height(Length::Fixed(sz))
                        .style(move |_| container::Style {
                            background: Some(iced::Background::Color(Color::from_rgba(
                                0.980,
                                0.800,
                                0.082,
                                0.4 + 0.6 * pulse,
                            ))),
                            border: Border {
                                radius: Radius::from(999.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                )
                .width(Length::Fixed(20.0))
                .align_x(Alignment::Center)
                .into()
            } else if is_downloaded {
                button(
                    container(svg(icons::handle(icons::CHECK_GREEN)).width(16).height(16))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::DeleteDownloadedTrack(t.clone()))
                .into()
            } else {
                Space::new().width(0).into()
            };

            rows_col = rows_col.push(
                button(
                    row![
                        container(text(format!("{}", disp_idx + 1)).size(12.5).color(TEXT_MUTED))
                            .width(Length::Fixed(28.0))
                            .align_x(Alignment::Center),
                        cover_box(img_cache, &t.thumbnail, 40.0, 7.0),
                        column![title_row, artist_link]
                            .spacing(2)
                            .width(Length::Fill),
                        dl_status_el,
                        text(fmt_time(t.duration)).size(12.5).color(TEXT_MUTED),
                        more_btn,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(theme::track_row_btn(is_playing))
                .on_press(Message::PlayPoolTrack(pl_pool.clone(), disp_idx)),
            );
        }
    }

    let panel = container(rows_col)
        .width(Length::Fill)
        .padding([10, 12])
        .style(theme::glass_panel_style);

    let body = column![hero, panel, Space::new().height(110)]
        .spacing(20)
        .padding([8, 24]);

    scrollable(body)
        .direction(theme::hidden_v_scroll())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
