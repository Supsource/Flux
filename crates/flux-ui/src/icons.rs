use crate::ICON;
use gpui::{AssetSource, SharedString, Styled, Svg, svg};
use std::borrow::Cow;

pub struct Icons;
macro_rules! glyphs {
    ($($name:ident : $path:literal),* $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum Icon { $($name),* }
        impl Icon {
            pub const ALL:&'static [Icon]=&[$(Self::$name),*];
            pub fn name(self)->&'static str{match self{$(Self::$name=>stringify!($name)),*}}
            pub fn draw(self,color:gpui::Hsla)->Svg{svg().text_color(color).path(self.name()).size(ICON).flex_none()}
        }
        impl AssetSource for Icons {
            fn list(&self,_:&str)->gpui::Result<Vec<SharedString>>{Ok(Icon::ALL.iter().map(|i|i.name().into()).collect())}
            fn load(&self,path:&str)->gpui::Result<Option<Cow<'static,[u8]>>>{
                Ok(match path{
                    $(stringify!($name)=>Some(Cow::Borrowed(concat!(
                    "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' width='20' height='20'><path fill='none' stroke='black' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round' d='",
                    $path,"'/></svg>").as_bytes())),)*
                    _=>None,
                })
            }
        }
    }
}
glyphs! {
    Star:"M10 2L12.5 7L18 8L14 12L15 18L10 15L5 18L6 12L2 8L7.5 7Z",
    Flux:"M2 9L7 3H18L15 6H8L2 13M5 16L10 10H15L12 13H10L7 17",
    Repository:"M4 15V4Q4 2 6 2H16V18H6A2 2 0 0 1 6 14H16M8 5V10M11 16V19",
    Folder:"M2 16V4H8L10 6H18V16ZM3 9H17",
    File:"M5 2H11L16 7V18H5ZM11 2V7H16",
    Branch:"M5 3V13M5 13C5 9 15 12 15 7M13 5a2 2 0 1 0 4 0a2 2 0 1 0-4 0M3 15a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
    Commit:"M2 10H6M14 10H18M6 10a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
    Merge:"M5 18V2L2 5M5 2L8 5M5 8C5 13 15 9 15 15V18",
    Fetch:"M4 9A6 6 0 0 1 16 8L13 6M16 8V4M16 11A6 6 0 0 1 4 12L7 14M4 12V16",
    Pull:"M10 2V14M5 9L10 14L15 9M3 17H17",
    Push:"M10 14V2M5 7L10 2L15 7M3 17H17",
    History:"M3 10A7 7 0 1 0 5 5L3 7M3 3V7H7M10 6V10L13 12",
    Search:"M14 14L18 18M2 9a7 7 0 1 0 14 0a7 7 0 1 0-14 0",
    Settings:"M2 6H8M12 6H18M2 14H5M9 14H18M8 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0M5 14a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
    Account:"M7 6a3 3 0 1 0 6 0a3 3 0 1 0-6 0M3 17C3 10 17 10 17 17",
    Bell:"M3 14H17L15 11V8A5 5 0 0 0 5 8V11ZM8 17Q10 19 12 17",
    Check:"M3 10L8 15L17 5",
    Warning:"M10 2L19 17H1ZM10 8V11M10 14V14.2",
    Error:"M2 10a8 8 0 1 0 16 0a8 8 0 1 0-16 0M10 6V11M10 14V14.2",
    Right:"M7 4L13 10L7 16",Down:"M4 7L10 13L16 7",Left:"M13 4L7 10L13 16",
    Panel:"M2 3H18V17H2ZM8 3V17",
    Close:"M5 5L15 15M5 15L15 5",Minimize:"M4 10H16",Maximize:"M3 3H17V17H3Z",
    System:"M2 3H18V14H2ZM10 14V17M6 17H14",
    Light:"M6 10a4 4 0 1 0 8 0a4 4 0 1 0-8 0M10 1V3M10 17V19M1 10H3M17 10H19M4 4L5 5M15 15L16 16M4 16L5 15M15 5L16 4",
    Dark:"M9 2A8 8 0 1 0 18 12A8 8 0 0 1 9 2",
    Command:"M3 5L8 10L3 15M10 15H17",Spinner:"M10 2A8 8 0 1 1 2 10",
}
