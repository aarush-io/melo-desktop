//! Opus for Symphonia, through the pure-Rust `opus-pure` decoder. YouTube's best streams are
//! Opus in WebM; Symphonia reads the WebM container but has no Opus decoder of its own.

use std::sync::LazyLock;

use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, GenericAudioBufferRef, layouts,
};
use symphonia::core::codecs::CodecInfo;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{
    CodecRegistry, RegisterableAudioDecoder, SupportedAudioCodec,
};
use symphonia::core::errors::{Error, Result, decode_error, unsupported_error};
use symphonia::core::packet::PacketRef;

/// Opus always decodes at 48 kHz here: it's the rate every Opus stream is coded at.
const RATE: u32 = 48_000;

/// Symphonia's own decoders, plus Opus.
pub(crate) static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder::<OpusDecoder>();
    registry
});

pub(crate) struct OpusDecoder {
    params: AudioCodecParameters,
    decoder: opus_pure::OpusDecoder,
    channels: usize,
    /// Samples per channel to drop from the start of the stream, from the `OpusHead`.
    pre_skip: usize,
    pcm: Vec<f32>,
    buf: AudioBuffer<f32>,
}

impl OpusDecoder {
    fn try_new(params: &AudioCodecParameters) -> Result<Self> {
        let channels = params.channels.as_ref().map_or(2, |c| c.count());
        if !(1..=2).contains(&channels) {
            return unsupported_error("opus: only mono and stereo are supported");
        }
        let decoder = opus_pure::OpusDecoder::new(RATE as i32, channels)
            .map_err(|_| Error::DecodeError("opus: could not start the decoder"))?;
        Ok(Self {
            params: params.clone(),
            decoder,
            channels,
            pre_skip: params.extra_data.as_deref().map_or(0, pre_skip),
            pcm: vec![0.0; opus_pure::MAX_PACKET_SAMPLES * channels],
            buf: buffer(channels, 960),
        })
    }
}

/// The pre-skip of an `OpusHead`: "OpusHead", version, channel count, then a little-endian u16.
fn pre_skip(head: &[u8]) -> usize {
    match head {
        [
            b'O',
            b'p',
            b'u',
            b's',
            b'H',
            b'e',
            b'a',
            b'd',
            _,
            _,
            lo,
            hi,
            ..,
        ] => usize::from(u16::from_le_bytes([*lo, *hi])),
        _ => 0,
    }
}

fn buffer(channels: usize, frames: usize) -> AudioBuffer<f32> {
    let layout = if channels == 1 {
        layouts::CHANNEL_LAYOUT_MONO
    } else {
        layouts::CHANNEL_LAYOUT_STEREO
    };
    AudioBuffer::new(AudioSpec::new(RATE, layout), frames)
}

impl AudioDecoder for OpusDecoder {
    fn codec_info(&self) -> &CodecInfo {
        &Self::supported_codecs()[0].info
    }

    fn reset(&mut self) {
        let _ = self.decoder.reset_state();
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        let frames = self
            .decoder
            .decode(packet.data, opus_pure::MAX_PACKET_SAMPLES, &mut self.pcm)
            .map_err(|_| Error::DecodeError("opus: invalid packet"))?;
        if frames == 0 {
            return decode_error("opus: empty packet");
        }
        if self.buf.capacity() < frames {
            self.buf = buffer(self.channels, frames);
        }
        self.buf.clear();
        self.buf.render_uninit(Some(frames));
        self.buf
            .copy_from_slice_interleaved(&&self.pcm[..frames * self.channels]);
        let skip = self.pre_skip.min(frames);
        self.pre_skip -= skip;
        self.buf.trim(
            packet.trim_start.get() as usize + skip,
            packet.trim_end.get() as usize,
        );
        Ok(self.buf.as_generic_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buf.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for OpusDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        _opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        Ok(Box::new(Self::try_new(params)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        const OPUS: &[SupportedAudioCodec] = &[SupportedAudioCodec {
            id: CODEC_ID_OPUS,
            info: CodecInfo {
                short_name: "opus",
                long_name: "Opus",
                profiles: &[],
            },
        }];
        OPUS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_pre_skip_from_the_header() {
        let head = [
            b"OpusHead".as_slice(),
            &[1, 2, 0x38, 0x01, 0x80, 0xBB, 0, 0, 0, 0, 0],
        ]
        .concat();
        assert_eq!(pre_skip(&head), 312);
        assert_eq!(pre_skip(b"nonsense"), 0);
    }
}
