use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use wda_core::{Error, Image, Rect, Result};
use windows::AI::MachineLearning::{
    LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
    LearningModelSession, TensorFloat,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::System::WinRT::{IMemoryBufferByteAccess, RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HSTRING, Interface};

// The part of the window that a model looks at, in a window this high. It is in the middle across.
#[derive(Clone, Copy)]
pub struct Part {
    pub window: f64,
    pub top: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    Graphics,
    Processor,
}

// Which device runs a model, and why the graphics card doesn't when it refused.
#[derive(Debug, Clone, Serialize)]
pub struct Runner {
    pub device: Device,
    pub refused: Option<String>,
}

pub struct Model {
    session: LearningModelSession,
    io: Mutex<Io>,
    runner: Runner,
    file: LearningModel,
    width: u32,
    tall: u32,
}

const INPUT: &str = "images";
const OUTPUT: &str = "output0";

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
) -> windows::core::Result<LearningModelSession> {
    let kind = match device {
        Device::Graphics => LearningModelDeviceKind::DirectXHighPerformance,
        Device::Processor => LearningModelDeviceKind::Cpu,
    };
    LearningModelSession::CreateFromModelOnDevice(model, &LearningModelDevice::Create(kind)?)
}

// The input and the answer stay bound, so that each look only writes and reads their numbers.
struct Io {
    binding: LearningModelBinding,
    input: TensorFloat,
    output: TensorFloat,
}

impl Io {
    fn new(session: &LearningModelSession, width: u32, tall: u32) -> windows::core::Result<Self> {
        let shape = [1, 3, i64::from(tall), i64::from(width)];
        let input = TensorFloat::CreateFromShapeArrayAndDataArray(
            &shape,
            &vec![0.0; 3 * width as usize * tall as usize],
        )?;
        let binding = LearningModelBinding::CreateFromSession(session)?;
        binding.Bind(&HSTRING::from(INPUT), &input)?;
        // Some graphics cards only fail at the first picture, so the answer's shape comes from one.
        let first: TensorFloat = session
            .Evaluate(&binding, &HSTRING::new())?
            .Outputs()?
            .Lookup(&HSTRING::from(OUTPUT))?
            .cast()?;
        let shape: Vec<i64> = first.Shape()?.into_iter().collect();
        let size = shape.iter().product::<i64>() as usize;
        let output = TensorFloat::CreateFromShapeArrayAndDataArray(&shape, &vec![0.0; size])?;
        binding.Bind(&HSTRING::from(OUTPUT), &output)?;
        Ok(Self {
            binding,
            input,
            output,
        })
    }

    fn fill(&self, picture: &Image, light: f32) -> windows::core::Result<()> {
        let pixels = picture.data.as_chunks::<4>().0;
        let scale = light / 255.0;
        numbers_of(&self.input, |numbers| {
            let (red, rest) = numbers.split_at_mut(pixels.len());
            let (green, blue) = rest.split_at_mut(pixels.len());
            let planes = red.iter_mut().zip(green.iter_mut()).zip(blue.iter_mut());
            for (((red, green), blue), pixel) in planes.zip(pixels) {
                *red = (f32::from(pixel[2]) * scale).min(1.0);
                *green = (f32::from(pixel[1]) * scale).min(1.0);
                *blue = (f32::from(pixel[0]) * scale).min(1.0);
            }
        })
    }

    fn evaluate(&self, session: &LearningModelSession) -> windows::core::Result<()> {
        session.Evaluate(&self.binding, &HSTRING::new()).map(drop)
    }

    fn answer(&self) -> windows::core::Result<Vec<f32>> {
        numbers_of(&self.output, |numbers| numbers.to_vec())
    }
}

fn numbers_of<T>(
    tensor: &TensorFloat,
    work: impl FnOnce(&mut [f32]) -> T,
) -> windows::core::Result<T> {
    let reference = tensor.CreateReference()?;
    let access: IMemoryBufferByteAccess = reference.cast()?;
    let (mut data, mut capacity) = (std::ptr::null_mut(), 0);
    #[expect(
        clippy::cast_ptr_alignment,
        reason = "Windows hands out the numbers of a float tensor aligned"
    )]
    // SAFETY: the buffer stays valid until the reference closes, and a tensor of floats holds
    // aligned floats.
    let numbers = unsafe {
        access.GetBuffer(&raw mut data, &raw mut capacity)?;
        std::slice::from_raw_parts_mut(data.cast::<f32>(), capacity as usize / size_of::<f32>())
    };
    let done = work(numbers);
    reference.Close()?;
    Ok(done)
}

impl Model {
    pub fn load(file: &[u8], width: u32, tall: u32) -> Result<Self> {
        // The graphics card is several times faster, but not every one can run it.
        Self::load_on(Device::Graphics, file, width, tall).or_else(|refused| {
            let mut model = Self::load_on(Device::Processor, file, width, tall)?;
            model.runner.refused = Some(refused.to_string());
            Ok(model)
        })
    }

    pub fn load_on(device: Device, file: &[u8], width: u32, tall: u32) -> Result<Self> {
        let file = read(file).map_err(|error| failed(&error))?;
        let session = session_on(device, &file).map_err(|error| failed(&error))?;
        let io = Io::new(&session, width, tall).map_err(|error| failed(&error))?;
        Ok(Self {
            session,
            io: Mutex::new(io),
            runner: Runner {
                device,
                refused: None,
            },
            file,
            width,
            tall,
        })
    }

    pub fn runner(&self) -> &Runner {
        &self.runner
    }

    pub fn about(&self, key: &str) -> Result<String> {
        self.file
            .Metadata()
            .and_then(|metadata| metadata.Lookup(&HSTRING::from(key)))
            .map(|value| value.to_string_lossy())
            .map_err(|error| failed(&error))
    }

    pub fn run(&self, picture: &Image, light: f32) -> Result<Vec<f32>> {
        let io = self.io();
        io.fill(picture, light)
            .and_then(|()| io.evaluate(&self.session))
            .and_then(|()| io.answer())
            .map_err(|error| failed(&error))
    }

    fn io(&self) -> MutexGuard<'_, Io> {
        self.io.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn fill(&self, picture: &Image, light: f32) -> Result<()> {
        self.io()
            .fill(picture, light)
            .map_err(|error| failed(&error))
    }

    pub fn evaluate(&self) -> Result<()> {
        self.io()
            .evaluate(&self.session)
            .map_err(|error| failed(&error))
    }

    pub fn answer(&self) -> Result<Vec<f32>> {
        self.io().answer().map_err(|error| failed(&error))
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
