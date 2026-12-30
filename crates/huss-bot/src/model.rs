use wda_core::{Error, Image, Rect, Result};
use windows::AI::MachineLearning::{
    LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
    LearningModelSession, TensorFloat,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HSTRING, Interface};

// The part of the window that a model looks at, in a window this high. It is in the middle across.
#[derive(Clone, Copy)]
pub struct Part {
    pub window: f64,
    pub top: f64,
}

// The middle counts from the middle of the window. Everything is in window heights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub kind: usize,
    pub middle: (f64, f64),
    pub turn: f64,
    pub size: (f64, f64),
}

const BOX_ROWS: usize = 4;
const SAME: f64 = 0.5;

#[derive(Debug, Clone, Copy)]
pub enum Device {
    Graphics,
    Processor,
}

pub struct Model {
    session: LearningModelSession,
    file: LearningModel,
    width: u32,
    tall: u32,
}

fn failed(error: &windows::core::Error) -> Error {
    Error::new(format!("Windows can't run the model: {error}"))
}

fn read(file: &[u8]) -> windows::core::Result<LearningModel> {
    // SAFETY: initializes WinRT for this thread only, and fails harmlessly when it already is.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(file)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let source = RandomAccessStreamReference::CreateFromStream(&stream)?;
    LearningModel::LoadFromStream(&source)
}

fn session_on(
    device: Device,
    model: &LearningModel,
    blank: &Image,
) -> windows::core::Result<LearningModelSession> {
    let kind = match device {
        Device::Graphics => LearningModelDeviceKind::DirectXHighPerformance,
        Device::Processor => LearningModelDeviceKind::Cpu,
    };
    let session =
        LearningModelSession::CreateFromModelOnDevice(model, &LearningModelDevice::Create(kind)?)?;
    // Some graphics cards only fail at the first picture.
    if matches!(device, Device::Graphics) {
        numbers_in(&evaluate(&session, &tensor_of(blank, 1.0)?)?)?;
    }
    Ok(session)
}

fn tensor_of(picture: &Image, light: f32) -> windows::core::Result<TensorFloat> {
    let pixels = picture.data.as_chunks::<4>().0;
    let colors: Vec<f32> = [2, 1, 0]
        .into_iter()
        .flat_map(|color| {
            pixels
                .iter()
                .map(move |pixel| (f32::from(pixel[color]) * light / 255.0).min(1.0))
        })
        .collect();
    let shape = [1, 3, i64::from(picture.height), i64::from(picture.width)];
    TensorFloat::CreateFromShapeArrayAndDataArray(&shape, &colors)
}

fn evaluate(
    session: &LearningModelSession,
    tensor: &TensorFloat,
) -> windows::core::Result<TensorFloat> {
    let binding = LearningModelBinding::CreateFromSession(session)?;
    binding.Bind(&HSTRING::from("images"), tensor)?;
    let result = session.Evaluate(&binding, &HSTRING::new())?;
    result.Outputs()?.Lookup(&HSTRING::from("output0"))?.cast()
}

fn numbers_in(answer: &TensorFloat) -> windows::core::Result<Vec<f32>> {
    let view = answer.GetAsVectorView()?;
    let mut read = vec![0.0; view.Size()? as usize];
    view.GetMany(0, &mut read)?;
    Ok(read)
}

impl Model {
    pub fn load(file: &[u8], width: u32, tall: u32) -> Result<Self> {
        // The graphics card is several times faster, but not every one can run it.
        Self::load_on(Device::Graphics, file, width, tall)
            .or_else(|_| Self::load_on(Device::Processor, file, width, tall))
    }

    pub fn load_on(device: Device, file: &[u8], width: u32, tall: u32) -> Result<Self> {
        let blank = Image::filled(width, tall, [0, 0, 0, 255]);
        let file = read(file).map_err(|error| failed(&error))?;
        let session = session_on(device, &file, &blank).map_err(|error| failed(&error))?;
        Ok(Self {
            session,
            file,
            width,
            tall,
        })
    }

    pub fn about(&self, key: &str) -> Result<String> {
        self.file
            .Metadata()
            .and_then(|metadata| metadata.Lookup(&HSTRING::from(key)))
            .map(|value| value.to_string_lossy())
            .map_err(|error| failed(&error))
    }

    pub fn run(&self, picture: &Image, light: f32) -> Result<Vec<f32>> {
        self.answer(&self.evaluate(&self.tensor(picture, light)?)?)
    }

    pub fn tensor(&self, picture: &Image, light: f32) -> Result<TensorFloat> {
        tensor_of(picture, light).map_err(|error| failed(&error))
    }

    pub fn evaluate(&self, tensor: &TensorFloat) -> Result<TensorFloat> {
        evaluate(&self.session, tensor).map_err(|error| failed(&error))
    }

    pub fn answer(&self, answer: &TensorFloat) -> Result<Vec<f32>> {
        numbers_in(answer).map_err(|error| failed(&error))
    }

    pub fn find_in_window(
        &self,
        frame: &Image,
        kinds: usize,
        least: impl Fn(usize) -> f32,
    ) -> Result<Vec<Found>> {
        let window = f64::from(self.tall);
        let picture = self.cut_out(frame, Part { window, top: 0.0 })?;
        let answer = self.run(&picture, 1.0)?;
        let middle = (f64::from(self.width) / window / 2.0, 0.5);
        Ok(found_in(&answer, kinds, window, middle, least))
    }

    pub fn cut_out(&self, frame: &Image, part: Part) -> Result<Image> {
        let scale = f64::from(frame.height) / part.window;
        let (wide, tall) = (f64::from(self.width) * scale, f64::from(self.tall) * scale);
        let area = Rect::new(
            (f64::from(frame.width) / 2.0 - wide / 2.0).round() as i32,
            (part.top * scale).round() as i32,
            wide.round() as i32,
            tall.round() as i32,
        );
        let seen = area.intersect(&Rect::new(0, 0, frame.width as i32, frame.height as i32));
        let crop = frame.crop(seen)?;
        if seen.width == area.width {
            return crop.resize(self.width, self.tall);
        }
        let mut padded = Image::filled(area.width as u32, area.height as u32, [0, 0, 0, 255]);
        let row = crop.width as usize * 4;
        let inset = (seen.x - area.x) as usize * 4;
        let rows = padded.data.chunks_exact_mut(area.width as usize * 4);
        for (into, from) in rows.zip(crop.data.chunks_exact(row)) {
            into[inset..inset + row].copy_from_slice(from);
        }
        padded.resize(self.width, self.tall)
    }
}

// Four rows place the boxes, one row for each kind says how likely it is, and the last one turns them.
fn found_in(
    answer: &[f32],
    kinds: usize,
    window: f64,
    middle: (f64, f64),
    least: impl Fn(usize) -> f32,
) -> Vec<Found> {
    let boxes = answer.len() / (BOX_ROWS + kinds + 1);
    let row = |number: usize, at: usize| answer[number * boxes + at];
    let mut found: Vec<(f32, Found)> = (0..boxes)
        .filter_map(|at| {
            let (kind, share) = (0..kinds)
                .map(|kind| (kind, row(BOX_ROWS + kind, at)))
                .max_by(|one, other| one.1.total_cmp(&other.1))?;
            (share >= least(kind)).then(|| {
                let place = |number: usize| f64::from(row(number, at)) / window;
                let found = Found {
                    kind,
                    middle: (place(0) - middle.0, place(1) - middle.1),
                    turn: f64::from(row(BOX_ROWS + kinds, at)),
                    size: (place(2), place(3)),
                };
                (share, found)
            })
        })
        .collect();
    found.sort_by(|one, other| other.0.total_cmp(&one.0));
    let mut kept: Vec<Found> = Vec::new();
    for (_, one) in found {
        let is_known = kept.iter().any(|better| {
            let gap = (one.middle.0 - better.middle.0).hypot(one.middle.1 - better.middle.1);
            better.kind == one.kind && gap < SAME * better.size.0.min(better.size.1)
        });
        if !is_known {
            kept.push(one);
        }
    }
    kept
}
