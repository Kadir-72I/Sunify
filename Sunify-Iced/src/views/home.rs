use crate::components::cover::{collage_cover_box, cover_box, LruImageCache};
use crate::icons;
use crate::message::{Message, PlayPool};
use crate::models::{fmt_time, split_artists, Playlist, RemotePlaylist, Route, Track};
use crate::theme::{self, TEXT_MUTED, TEXT_PRIMARY};
use iced::border::Radius;
use iced::widget::{
    button, column, container, mouse_area, row, scrollable, stack, svg, text, Id, Space,
};
use iced::{mouse, Alignment, Border, Color, Element, Length};

pub const CONTINUE_SCROLL_ID: &str = "home_continue_scroll";

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    recent: &[Track],
    daily_mixes: &[Playlist],
    recommended_tracks: &[Track],
    recommended_playlists: &[RemotePlaylist],
    current_track: Option<&Track>,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let header_row = row![
        svg(icons::handle(icons::SPARKLES)).width(16).height(16),
        text("Günlük Mixler").size(19).color(TEXT_PRIMARY),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut mixes_row = row![].spacing(14);
    for (idx, mix) in daily_mixes.iter().enumerate() {
        let urls: Vec<String> = mix
            .tracks
            .iter()
            .filter_map(|t| (!t.thumbnail.is_empty()).then_some(t.thumbnail.clone()))
            .collect();
        let sub = if mix.tracks.is_empty() {
            mix.author
                .clone()
                .unwrap_or_else(|| "Hazırlanıyor...".to_string())
        } else {
            let mut artists: Vec<String> = Vec::new();
            for t in &mix.tracks {
                if !t.artist.is_empty() && !artists.contains(&t.artist) {
                    artists.push(t.artist.clone());
                    if artists.len() >= 2 {
                        break;
                    }
                }
            }
            if artists.is_empty() {
                format!("{} şarkı", mix.tracks.len())
            } else {
                format!("{} şarkı · {}", mix.tracks.len(), artists.join(", "))
            }
        };
        let badge = container(
            row![
                text("MIX ")
                    .size(10.5)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.80)),
                text(format!("{}", idx + 1))
                    .size(11.5)
                    .color(Color::from_rgb(0.980, 0.800, 0.082)),
            ]
            .align_y(Alignment::Center),
        )
        .padding([3, 8])
        .style(|_| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.05, 0.05, 0.07, 0.78,
            ))),
            border: Border {
                color: Color::from_rgba(0.980, 0.800, 0.082, 0.35),
                width: 1.0,
                radius: Radius::from(999.0),
            },
            ..Default::default()
        });

        let cover_with_badge: Element<'a, Message> = stack![
            collage_cover_box(img_cache, &urls, 154.0, 12.0),
            container(badge)
                .width(Length::Fixed(154.0))
                .height(Length::Fixed(154.0))
                .padding(8)
                .align_x(Alignment::Start)
                .align_y(Alignment::End),
        ]
        .into();

        mixes_row = mixes_row.push(mix_card(
            cover_with_badge,
            mix.name.clone(),
            sub,
            Message::Navigate(Route::Playlist(mix.id.clone())),
        ));
    }

    // Size Önerilen Şarkılar (personalized recommendations based on listened tracks/artists/genres)
    let mut left_col = column![].spacing(4).width(Length::FillPortion(1));
    let mut right_col = column![].spacing(4).width(Length::FillPortion(1));

    if recommended_tracks.is_empty() {
        left_col = left_col.push(
            text("Zevkine göre şarkılar hazırlanıyor...")
                .size(13)
                .color(TEXT_MUTED),
        );
    } else {
        for (idx, t) in recommended_tracks.iter().take(10).enumerate() {
            let is_playing = current_track
                .map(|ct| ct.key() == t.key())
                .unwrap_or(false);
            let row_el = recommended_row(t, idx, is_playing, img_cache);
            if idx < 5 {
                left_col = left_col.push(row_el);
            } else {
                right_col = right_col.push(row_el);
            }
        }
    }

    let recommended_panel = container(row![left_col, right_col].spacing(16))
        .width(Length::Fill)
        .padding([12, 14])
        .style(theme::glass_panel_style);

    // Sana Önerilen Playlistler (playlists containing songs/artists you listen to)
    let mut rec_pl_row = row![].spacing(14);
    if recommended_playlists.is_empty() {
        rec_pl_row = rec_pl_row.push(
            container(
                text("Dinlediğin şarkılara göre çalma listeleri yükleniyor...")
                    .size(13)
                    .color(TEXT_MUTED),
            )
            .padding([12, 4]),
        );
    } else {
        for pl in recommended_playlists.iter().take(10) {
            let sub = if pl.track_count > 0 {
                format!("{} • {} parça", pl.source, pl.track_count)
            } else {
                pl.author.clone()
            };
            rec_pl_row = rec_pl_row.push(mix_card(
                cover_box(img_cache, &pl.cover, 148.0, 12.0),
                pl.title.clone(),
                sub,
                Message::OpenRemotePlaylist(pl.clone()),
            ));
        }
    }

    // Kaldığın yerden devam et (up to 20 tracks with left/right arrow controls)
    let cont_slice: &[Track] = if !recent.is_empty() {
        &recent[..recent.len().min(20)]
    } else {
        &recommended_tracks[..recommended_tracks.len().min(20)]
    };

    let mut cont_row = row![].spacing(14);
    for (idx, t) in cont_slice.iter().enumerate() {
        cont_row = cont_row.push(mix_card(
            cover_box(img_cache, &t.thumbnail, 144.0, 12.0),
            t.title.clone(),
            t.artist.clone(),
            Message::PlayPoolTrack(PlayPool::HomeContinue, idx),
        ));
    }

    let arrow_btn = |icon: &'static [u8], delta: f32| {
        button(
            container(svg(icons::handle(icon)).width(14).height(14))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(theme::glass_btn(999.0, false))
        .on_press(Message::ScrollContinue(delta))
    };

    let continue_header = row![
        text("Kaldığın yerden devam et").size(19).color(TEXT_PRIMARY),
        Space::new().width(Length::Fill),
        arrow_btn(icons::CHEVRON_LEFT, -480.0),
        arrow_btn(icons::CHEVRON_RIGHT, 480.0),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let body = column![
        header_row,
        scrollable(mixes_row).direction(theme::hidden_h_scroll()),
        Space::new().height(8),
        text("Size Önerilen Şarkılar").size(19).color(TEXT_PRIMARY),
        recommended_panel,
        Space::new().height(8),
        text("Sana Önerilen Playlistler").size(19).color(TEXT_PRIMARY),
        scrollable(rec_pl_row).direction(theme::hidden_h_scroll()),
        Space::new().height(8),
        continue_header,
        scrollable(cont_row)
            .id(Id::new(CONTINUE_SCROLL_ID))
            .direction(theme::hidden_h_scroll()),
        Space::new().height(110),
    ]
    .spacing(12)
    .padding([4, 24]);

    scrollable(body)
        .direction(theme::hidden_v_scroll())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn mix_card<'a>(
    cover: Element<'a, Message>,
    title: String,
    sub: String,
    msg: Message,
) -> Element<'a, Message> {
    button(
        column![
            cover,
            text(title).size(13).color(TEXT_PRIMARY),
            text(sub).size(11.5).color(TEXT_MUTED),
        ]
        .spacing(6)
        .width(Length::Fixed(154.0)),
    )
    .padding(6)
    .style(theme::ghost_btn(12.0, false))
    .on_press(msg)
    .into()
}

fn recommended_row<'a>(
    t: &Track,
    idx: usize,
    is_playing: bool,
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let first_artist = split_artists(&t.artist)
        .into_iter()
        .next()
        .unwrap_or_else(|| "Sanatçı".to_string());

    let artist_link = mouse_area(text(t.artist.clone()).size(11.5).color(TEXT_MUTED))
        .on_press(Message::Navigate(Route::Artist(first_artist)))
        .interaction(mouse::Interaction::Pointer);

    let more_btn = button(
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
    .on_press(Message::OpenContextMenu(t.clone(), None));

    let title_color = if is_playing {
        Color::from_rgb(0.980, 0.800, 0.082)
    } else {
        TEXT_PRIMARY
    };

    button(
        row![
            cover_box(img_cache, &t.thumbnail, 40.0, 7.0),
            column![
                text(t.title.clone()).size(13).color(title_color),
                artist_link,
            ]
            .spacing(2)
            .width(Length::Fill),
            text(fmt_time(t.duration)).size(12).color(TEXT_MUTED),
            more_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 8])
    .style(theme::track_row_btn(is_playing))
    .on_press(Message::PlayPoolTrack(PlayPool::HomeRecommended, idx))
    .into()
}
