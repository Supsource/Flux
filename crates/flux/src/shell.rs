use super::{Session, toggle_sidebar};
use gpui::{Context, FontWeight, Window, div, prelude::*, px, rgb};

pub struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hidden = cx.global::<Session>().preferences.sidebar_hidden;
        let muted = rgb(0x99a2b3);
        let border = rgb(0x30333b);
        div()
            .size_full()
            .flex()
            .bg(rgb(0x17191e))
            .text_color(rgb(0xedeff4))
            .text_sm()
            .when(!hidden, |row| {
                row.child(
                    div()
                        .flex_none()
                        .w(px(224.))
                        .h_full()
                        .bg(rgb(0x1e2128))
                        .border_r_1()
                        .border_color(border)
                        .p_5()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Repositories"),
                        )
                        .child(div().mt_4().text_color(muted).child("No repositories")),
                )
            })
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(50.))
                            .px_4()
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .id("sidebar")
                                    .cursor_pointer()
                                    .rounded_md()
                                    .px_2()
                                    .py_1()
                                    .text_color(muted)
                                    .hover(|s| s.bg(rgb(0x292d36)).text_color(rgb(0xffffff)))
                                    .on_click(|_, _, cx| toggle_sidebar(cx))
                                    .child(if hidden {
                                        "Show sidebar"
                                    } else {
                                        "Hide sidebar"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(0x86dcc5))
                                    .child("Flux"),
                            )
                            .child(div().text_color(muted).child("No repository open")),
                    ),
            )
    }
}
