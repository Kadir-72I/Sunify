use crate::components::cover::{collage_cover_box, system_cover_box, LruImageCache};
use crate::icons;
use crate::message::Message;
use crate::models::{LibraryFilter, LibraryLayout, Playlist, Route, SystemCollection, Track};
use crate::theme::{self, BG_BASE, TEXT_MUTED, TEXT_PRIMARY};
use iced::widget::{button, column, container, row, scrollable, svg, text, text_input, Space};
use iced::{Alignment, Element, Length};

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    filter: LibraryFilter,
    layout: LibraryLayout,
    query: &str,
    liked: &[Track],
    cached: &[Track],
    device: &[Track],
    playlists: &[Playlist],
    img_cache: &LruImageCache,
) -> Element<'a, Message> {
    let pill = |label: &'static str, target: LibraryFilter| {
        let active = filter == target;
        button(
            text(label)
                .size(12.5)
                .color(if active { BG_BASE } else { TEXT_PRIMARY }),
        )
        .padding([7, 14])
        .style(theme::glass_btn(999.0, active))
        .on_press(Message::SetLibraryFilter(target))
    };

    let filter_pills = row![
        pill("Tümü", LibraryFilter::All),
        pill("Çalma Listeleri", LibraryFilter::Playlists),
        pill("Albümler", LibraryFilter::Albums),
        pill("Sanatçılar", LibraryFilter::Artists),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let search_input = text_input("Kitaplıkta ara...", query)
        .on_input(Message::SetLibrarySearch)
        .padding([7, 12])
        .size(12.5)
        .width(Length::Fixed(190.0))
        .style(theme::glass_input_style);

    let grid_btn = button(
        container(svg(icons::handle(icons::GRID)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(theme::glass_btn(10.0, layout == LibraryLayout::Grid))
    .on_press(Message::SetLibraryLayout(LibraryLayout::Grid));

    let list_btn = button(
        container(svg(icons::handle(icons::LIST)).width(15).height(15))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(theme::glass_btn(10.0, layout == LibraryLayout::List))
    .on_press(Message::SetLibraryLayout(LibraryLayout::List));

    let create_btn = button(
        row![
            svg(icons::handle(icons::PLUS_DARK)).width(14).height(14),
            text("Çalma listesi oluştur").size(12.5).color(BG_BASE),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([8, 15])
    .style(theme::white_cta_btn(999.0))
    .on_press(Message::OpenCreatePlaylistModal);

    let toolbar = row![
        filter_pills,
        Space::new().width(Length::Fill),
        search_input,
        grid_btn,
        list_btn,
        create_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // Collect items
    struct LibItem {
        id: String,
        title: String,
        sub: String,
        sys: Option<SystemCollection>,
        collage: Vec<String>,
        kind: String,
    }

    let mut items = vec![
        LibItem {
            id: SystemCollection::Liked.id().to_string(),
            title: "Beğenilen Şarkılar".to_string(),
            sub: format!("{} şarkı", liked.len()),
            sys: Some(SystemCollection::Liked),
            collage: Vec::new(),
            kind: "playlists".to_string(),
        },
        LibItem {
            id: SystemCollection::Cached.id().to_string(),
            title: "Cached songs".to_string(),
            sub: format!("{} parça • İndirilenler", cached.len()),
            sys: Some(SystemCollection::Cached),
            collage: Vec::new(),
            kind: "playlists".to_string(),
        },
        LibItem {
            id: SystemCollection::Device.id().to_string(),
            title: "On this device".to_string(),
            sub: format!("{} parça • Cihaz", device.len()),
            sys: Some(SystemCollection::Device),
            collage: Vec::new(),
            kind: "playlists".to_string(),
        },
    ];

    for pl in playlists {
        items.push(LibItem {
            id: pl.id.clone(),
            title: pl.name.clone(),
            sub: format!("{} parça", pl.tracks.len()),
            sys: None,
            collage: pl
                .tracks
                .iter()
                .filter_map(|t| (!t.thumbnail.is_empty()).then_some(t.thumbnail.clone()))
                .collect(),
            kind: pl.kind.clone(),
        });
    }

    let q = query.trim().to_lowercase();
    items.retain(|it| {
        let filter_ok = match filter {
            LibraryFilter::All => true,
            LibraryFilter::Playlists => it.kind == "playlists",
            LibraryFilter::Albums => it.kind == "albums",
            LibraryFilter::Artists => it.kind == "artists",
        };
        let query_ok = q.is_empty() || it.title.to_lowercase().contains(&q);
        filter_ok && query_ok
    });

    let cards_el: Element<'a, Message> = if items.is_empty() {
        text("Eşleşen içerik bulunamadı.").size(13).color(TEXT_MUTED).into()
    } else if layout == LibraryLayout::List {
        let mut list_col = column![].spacing(6);
        for it in items {
            let thumb = if let Some(s) = it.sys {
                system_cover_box(s, 46.0, 9.0)
            } else {
                collage_cover_box(img_cache, &it.collage, 46.0, 9.0)
            };
            list_col = list_col.push(
                button(
                    row![
                        thumb,
                        column![
                            text(it.title).size(14).color(TEXT_PRIMARY),
                            text(it.sub).size(12).color(TEXT_MUTED),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(theme::track_row_btn(false))
                .on_press(Message::Navigate(Route::Playlist(it.id))),
            );
        }
        list_col.into()
    } else {
        let mut grid_rows = column![].spacing(14);
        let cols = 5usize;
        for chunk in items.chunks(cols) {
            let mut r = row![].spacing(14);
            for it in chunk {
                let thumb = if let Some(s) = it.sys {
                    system_cover_box(s, 152.0, 12.0)
                } else {
                    collage_cover_box(img_cache, &it.collage, 152.0, 12.0)
                };
                r = r.push(
                    button(
                        column![
                            thumb,
                            text(it.title.clone()).size(13).color(TEXT_PRIMARY),
                            text(it.sub.clone()).size(11.5).color(TEXT_MUTED),
                        ]
                        .spacing(6)
                        .width(Length::Fixed(152.0)),
                    )
                    .padding(6)
                    .style(theme::ghost_btn(12.0, false))
                    .on_press(Message::Navigate(Route::Playlist(it.id.clone()))),
                );
            }
            grid_rows = grid_rows.push(r);
        }
        grid_rows.into()
    };

    let body = column![
        text("Kitaplık").size(28).color(TEXT_PRIMARY),
        toolbar,
        Space::new().height(4),
        cards_el,
        Space::new().height(110),
    ]
    .spacing(14)
    .padding([4, 24]);

    scrollable(body)
        .direction(theme::hidden_v_scroll())
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
