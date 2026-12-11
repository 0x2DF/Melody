//! The system's default output device, through `cpal`.

use std::any::Any;
use std::sync::mpsc::Sender;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::render::{Backend, Lost, Renderer};

#[derive(Default)]
pub struct DeviceBackend;

/// Whether the device is still plugged in and enabled.
fn present(id: &cpal::DeviceId) -> bool {
    cpal::default_host()
        .output_devices()
        .is_ok_and(|mut devices| devices.any(|device| device.id().is_ok_and(|other| other == *id)))
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut renderer: Renderer,
    lost: Sender<Lost>,
) -> Result<Stream, cpal::Error> {
    let id = device.id().ok();
    let mut samples = Vec::new();
    device.build_output_stream(
        config,
        move |output: &mut [T], _| {
            // Grows only on the first callback.
            samples.resize(output.len(), 0.0);
            renderer.fill(&mut samples);
            for (out, sample) in output.iter_mut().zip(&samples) {
                *out = T::from_sample(*sample);
            }
        },
        move |error| match error.kind() {
            ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
                tracing::info!(%error, "the audio output changed");
                let removed = !id.as_ref().is_some_and(present);
                let _ = lost.send(if removed {
                    Lost::Removed
                } else {
                    Lost::Changed
                });
            }
            _ => tracing::warn!(%error, "audio output error"),
        },
        None,
    )
}

impl Backend for DeviceBackend {
    fn open(
        &mut self,
        renderer: &mut dyn FnMut(u32, u16) -> Renderer,
        lost: Sender<Lost>,
    ) -> Result<Box<dyn Any>, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let supported = device
            .default_output_config()
            .map_err(|error| error.to_string())?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let renderer = renderer(config.sample_rate, config.channels);
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, renderer, lost),
            SampleFormat::I16 => build::<i16>(&device, config, renderer, lost),
            SampleFormat::I32 => build::<i32>(&device, config, renderer, lost),
            SampleFormat::U16 => build::<u16>(&device, config, renderer, lost),
            other => return Err(format!("unsupported sample format {other}")),
        }
        .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(Box::new(stream))
    }
}
