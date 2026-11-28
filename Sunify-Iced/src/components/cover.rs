use crate::icons;
use crate::message::Message;
use crate::models::SystemCollection;
use crate::theme;
use iced::border::Radius;
use iced::widget::{column, container, image, row, svg, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};
use std::collections::{HashMap, VecDeque};

const MAX_CACHED_TEXTURES: usize = 180;

#[derive(Default)]
pub struct LruImageCache {
    map: HashMap<(String, u32), image::Handle>,
    order: VecDeque<(String, u32)>,
}

impl LruImageCache {
    pub fn bucket_for(size: f32) -> u32 {
        if size <= 96.0 {
            96
        } else if size <= 256.0 {
            256
        } else {
            512
        }
    }

    pub fn contains(&self, url: &str, bucket: u32) -> bool {
        self.map.contains_key(&(url.to_string(), bucket))
    }

    pub fn insert(&mut self, url: String, bucket: u32, handle: image::Handle) {
        let key = (url, bucket);
        if self.map.contains_key(&key) {
            self.map.insert(key, handle);
            return;
        }
        if self.order.len() >= MAX_CACHED_TEXTURES {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, handle);
    }

    pub fn get_best(&self, url: &str, desired_bucket: u32) -> Option<&image::Handle> {
        if url.is_empty() {
            return None;
        }
        if let Some(h) = self.map.get(&(url.to_string(), desired_bucket)) {
            return Some(h);
        }
        for b in [256u32, 512, 96] {
            if let Some(h) = self.map.get(&(url.to_string(), b)) {
                return Some(h);
            }
        }
        None
    }

    pub fn trim_for_background(&mut self, keep_url: Option<&str>) {
        if let Some(keep) = keep_url.filter(|s| !s.is_empty()) {
            self.map.retain(|(u, _), _| u == keep);
            self.order.retain(|(u, _)| u == keep);
        } else {
            self.map.clear();
            self.order.clear();
        }
    }
}

pub fn cover_box<'a>(
    img_cache: &LruImageCache,
    url: &str,
    size: f32,
    radius: f32,
) -> Element<'a, Message> {
    let bucket = LruImageCache::bucket_for(size);
    if let Some(handle) = img_cache.get_best(url, bucket) {
        return container(
            image(handle.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .content_fit(iced::ContentFit::Cover),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                width: 1.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        })
        .into();
    }

    container(
        svg(icons::handle(icons::MUSIC_NOTE))
            .width(Length::Fixed(size * 0.44))
            .height(Length::Fixed(size * 0.44)),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| theme::glass_surface(0.06, 0.08, radius))
    .into()
}

pub fn system_cover_box<'a>(kind: SystemCollection, size: f32, radius: f32) -> Element<'a, Message> {
    let (c1, c2, icon_bytes) = match kind {
        SystemCollection::Liked => (
            Color::from_rgb8(99, 102, 241),
            Color::from_rgb8(139, 92, 246),
            icons::HEART_FILLED,
        ),
        SystemCollection::Cached => (
            Color::from_rgb8(120, 53, 15),
            Color::from_rgb8(217, 119, 6),
            icons::CLOCK,
        ),
        SystemCollection::Device => (
            Color::from_rgb8(17, 94, 89),
            Color::from_rgb8(13, 148, 136),
            icons::FOLDER_MUSIC,
        ),
    };

    container(
        svg(icons::handle(icon_bytes))
            .width(Length::Fixed(size * 0.42))
            .height(Length::Fixed(size * 0.42)),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| theme::sys_gradient_card(c1, c2, radius))
    .into()
}

pub fn collage_cover_box<'a>(
    img_cache: &LruImageCache,
    urls: &[String],
    size: f32,
    radius: f32,
) -> Element<'a, Message> {
    if urls.len() >= 4 {
        let half = size / 2.0;
        let grid = column![
            row![
                cover_box(img_cache, &urls[0], half, 0.0),
                cover_box(img_cache, &urls[1], half, 0.0),
            ],
            row![
                cover_box(img_cache, &urls[2], half, 0.0),
                cover_box(img_cache, &urls[3], half, 0.0),
            ],
        ];
        return container(grid)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
                    width: 1.0,
                    radius: Radius::from(radius),
                },
                ..Default::default()
            })
            .into();
    }

    let first = urls.first().map(|s| s.as_str()).unwrap_or("");
    cover_box(img_cache, first, size, radius)
}

pub fn circular_avatar<'a>(
    img_cache: &LruImageCache,
    url: &str,
    size: f32,
) -> Element<'a, Message> {
    let radius = size / 2.0;
    let bucket = LruImageCache::bucket_for(size);
    if let Some(handle) = img_cache.get_best(url, bucket) {
        return container(
            image(handle.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .content_fit(iced::ContentFit::Cover),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                width: 1.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        })
        .into();
    }
    container(Space::new())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: Radius::from(radius),
            },
            ..Default::default()
        })
        .into()
}

pub fn explicit_badge<'a>() -> Element<'a, Message> {
    container(
        text("E")
            .size(9)
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
    )
    .padding([1, 4])
    .style(|_| container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: Radius::from(3.0),
        },
        ..Default::default()
    })
    .into()
}
