#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Pen,
    Highlight,
    Erase,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Text,
    Crop,
    Pan,
    Resize,
    Blur,
    Pixelate,
    Step,
    Sample,
    Redact,
    DoubleArrow,
}
const TOOLS: [Tool; 17] = [
    Tool::Pen,
    Tool::Highlight,
    Tool::Erase,
    Tool::Line,
    Tool::Arrow,
    Tool::Rectangle,
    Tool::Ellipse,
    Tool::Text,
    Tool::Crop,
    Tool::Pan,
    Tool::Resize,
    Tool::Blur,
    Tool::Pixelate,
    Tool::Step,
    Tool::Sample,
    Tool::Redact,
    Tool::DoubleArrow,
];

struct Mask {
    width: u32,
    height: u32,
    coverage: Vec<u8>,
}
struct Mark {
    number: u32,
    tool: Tool,
    points: Vec<(u32, u32)>,
    color: u32,
    width: u32,
    opacity: u8,
    fill: bool,
    mask: Option<Mask>,
}
