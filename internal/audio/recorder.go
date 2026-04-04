package audio

import (
	"bytes"
	"encoding/binary"
	"errors"
	"math"
	"os"
	"path/filepath"
	"sync"
	"time"

	"github.com/gen2brain/malgo"
	"github.com/go-audio/audio"
	"github.com/go-audio/wav"
)

type Recorder struct {
	context      *malgo.AllocatedContext
	device       *malgo.Device
	samples      []float32
	mu           sync.Mutex
	isRecording  bool
	isPaused     bool
	amplitude    float32
	sampleRate   uint32
	recoveryPath string
	recoveryFile *os.File
}

func NewRecorder(sampleRate uint32, configDir string) (*Recorder, error) {
	ctx, err := malgo.InitContext(nil, malgo.ContextConfig{}, nil)
	if err != nil {
		return nil, err
	}

	return &Recorder{
		context:      ctx,
		samples:      make([]float32, 0),
		sampleRate:   sampleRate,
		recoveryPath: filepath.Join(configDir, "recovery.bin"),
	}, nil
}

func (r *Recorder) TogglePause() bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.isPaused = !r.isPaused
	return r.isPaused
}

func (r *Recorder) Start() error {
	// Open recovery file for appending
	f, err := os.OpenFile(r.recoveryPath, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, 0644)
	if err == nil {
		r.recoveryFile = f
	}

	deviceConfig := malgo.DefaultDeviceConfig(malgo.Capture)
	deviceConfig.Capture.Format = malgo.FormatF32
	deviceConfig.Capture.Channels = 1
	deviceConfig.SampleRate = r.sampleRate

	onRec := func(pSampleOut, pSampleIn []byte, frameCount uint32) {
		if !r.isRecording {
			return
		}
		
		r.mu.Lock()
		if r.isPaused {
			r.mu.Unlock()
			return
		}
		r.mu.Unlock()

		samples := make([]float32, frameCount)
		for i := uint32(0); i < frameCount; i++ {
			bits := uint32(pSampleIn[i*4]) | uint32(pSampleIn[i*4+1])<<8 | uint32(pSampleIn[i*4+2])<<16 | uint32(pSampleIn[i*4+3])<<24
			samples[i] = math.Float32frombits(bits)
		}

		r.mu.Lock()
		r.samples = append(r.samples, samples...)
		
		// Write to recovery file
		if r.recoveryFile != nil {
			_ = binary.Write(r.recoveryFile, binary.LittleEndian, samples)
		}

		if frameCount > 0 {
			rms := ComputeRMS(samples)
			if rms > r.amplitude {
				r.amplitude = rms
			}
		}
		r.mu.Unlock()
	}

	deviceCallbacks := malgo.DeviceCallbacks{
		Data: onRec,
	}

	device, err := malgo.InitDevice(r.context.Context, deviceConfig, deviceCallbacks)
	if err != nil {
		return err
	}

	err = device.Start()
	if err != nil {
		return err
	}

	r.device = device
	r.isRecording = true
	return nil
}

func (r *Recorder) Stop() {
	r.mu.Lock()
	r.isRecording = false
	dev := r.device
	r.device = nil
	r.mu.Unlock()

	if dev != nil {
		dev.Stop()
		dev.Uninit()
	}

	r.mu.Lock()
	if r.recoveryFile != nil {
		_ = r.recoveryFile.Close()
		r.recoveryFile = nil
	}
	r.mu.Unlock()
}

func (r *Recorder) Close() {
	r.Stop()

	r.mu.Lock()
	ctx := r.context
	r.context = nil
	r.mu.Unlock()

	if ctx != nil {
		ctx.Uninit()
		ctx.Free()
	}
}

func (r *Recorder) GetAmplitude() float32 {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.amplitude
}

// ConsumeAmplitude returns the peak RMS amplitude observed since the previous call and resets it.
func (r *Recorder) ConsumeAmplitude() float32 {
	r.mu.Lock()
	defer r.mu.Unlock()
	amp := r.amplitude
	r.amplitude = 0
	return amp
}

// ComputeRMS returns the DC-removed root-mean-square amplitude of samples in [0, 1+].
func ComputeRMS(samples []float32) float32 {
	if len(samples) == 0 {
		return 0
	}
	var mean float64
	for _, s := range samples {
		mean += float64(s)
	}
	mean /= float64(len(samples))

	var sqSum float64
	for _, s := range samples {
		d := float64(s) - mean
		sqSum += d * d
	}
	return float32(math.Sqrt(sqSum / float64(len(samples))))
}

func (r *Recorder) SampleCount() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return len(r.samples)
}

func (r *Recorder) Duration() time.Duration {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.sampleRate == 0 {
		return 0
	}
	return time.Duration(len(r.samples)) * time.Second / time.Duration(r.sampleRate)
}

// EncodeWAV encodes the recorded samples into an in-memory 16-bit mono PCM WAV byte slice.
func (r *Recorder) EncodeWAV() ([]byte, error) {
	r.mu.Lock()
	samples := make([]float32, len(r.samples))
	copy(samples, r.samples)
	sampleRate := r.sampleRate
	r.mu.Unlock()

	if len(samples) == 0 {
		return nil, errors.New("no audio samples recorded")
	}
	return EncodeWAVSamples(samples, sampleRate)
}

// EncodeWAVSamples encodes float32 mono samples into a 16-bit PCM WAV byte slice.
func EncodeWAVSamples(samples []float32, sampleRate uint32) ([]byte, error) {
	if len(samples) == 0 {
		return nil, errors.New("no audio samples to encode")
	}
	if sampleRate == 0 {
		sampleRate = 44100
	}

	numSamples := len(samples)
	dataSize := uint32(numSamples * 2) // 16-bit mono = 2 bytes per sample
	fileSize := 36 + dataSize

	var buf bytes.Buffer
	buf.Grow(44 + int(dataSize))

	// RIFF header
	buf.WriteString("RIFF")
	_ = binary.Write(&buf, binary.LittleEndian, fileSize)
	buf.WriteString("WAVE")

	// fmt subchunk
	buf.WriteString("fmt ")
	_ = binary.Write(&buf, binary.LittleEndian, uint32(16))     // PCM chunk size
	_ = binary.Write(&buf, binary.LittleEndian, uint16(1))      // AudioFormat = PCM
	_ = binary.Write(&buf, binary.LittleEndian, uint16(1))      // NumChannels = 1
	_ = binary.Write(&buf, binary.LittleEndian, sampleRate)     // SampleRate
	_ = binary.Write(&buf, binary.LittleEndian, sampleRate*2)   // ByteRate = SampleRate * NumChannels * BitsPerSample/8
	_ = binary.Write(&buf, binary.LittleEndian, uint16(2))      // BlockAlign = NumChannels * BitsPerSample/8
	_ = binary.Write(&buf, binary.LittleEndian, uint16(16))     // BitsPerSample = 16

	// data subchunk
	buf.WriteString("data")
	_ = binary.Write(&buf, binary.LittleEndian, dataSize)

	for _, s := range samples {
		if s > 1.0 {
			s = 1.0
		} else if s < -1.0 {
			s = -1.0
		}
		_ = binary.Write(&buf, binary.LittleEndian, int16(s*32767))
	}

	return buf.Bytes(), nil
}

func (r *Recorder) Save(path string, format string) (string, error) {
	r.mu.Lock()
	samples := make([]float32, len(r.samples))
	copy(samples, r.samples)
	r.mu.Unlock()

	dir := filepath.Dir(path)
	if _, err := os.Stat(dir); os.IsNotExist(err) {
		err := os.MkdirAll(dir, 0755)
		if err != nil {
			return "", err
		}
	}

	f, err := os.Create(path)
	if err != nil {
		return "", err
	}
	defer f.Close()

	e := wav.NewEncoder(f, int(r.sampleRate), 16, 1, 1)
	
	intSamples := make([]int, len(samples))
	for i, s := range samples {
		intSamples[i] = int(s * 32767)
	}

	buf := &audio.IntBuffer{
		Data: intSamples,
		Format: &audio.Format{
			SampleRate: int(r.sampleRate),
			NumChannels: 1,
		},
	}

	if err := e.Write(buf); err != nil {
		return "", err
	}

	if err := e.Close(); err != nil {
		return "", err
	}

	// Successful save, delete recovery file
	_ = os.Remove(r.recoveryPath)

	return path, nil
}

func (r *Recorder) ClearRecovery() {
	_ = os.Remove(r.recoveryPath)
}

func LoadRecovery(path string) ([]float32, error) {
	f, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer f.Close()

	info, err := f.Stat()
	if err != nil {
		return nil, err
	}

	count := info.Size() / 4
	samples := make([]float32, count)
	err = binary.Read(f, binary.LittleEndian, &samples)
	if err != nil {
		return nil, err
	}

	return samples, nil
}

func SaveSamples(path string, samples []float32, sampleRate uint32) error {
	dir := filepath.Dir(path)
	if _, err := os.Stat(dir); os.IsNotExist(err) {
		err := os.MkdirAll(dir, 0755)
		if err != nil {
			return err
		}
	}

	f, err := os.Create(path)
	if err != nil {
		return err
	}
	defer f.Close()

	e := wav.NewEncoder(f, int(sampleRate), 16, 1, 1)
	
	intSamples := make([]int, len(samples))
	for i, s := range samples {
		intSamples[i] = int(s * 32767)
	}

	buf := &audio.IntBuffer{
		Data: intSamples,
		Format: &audio.Format{
			SampleRate: int(sampleRate),
			NumChannels: 1,
		},
	}

	if err := e.Write(buf); err != nil {
		return err
	}

	return e.Close()
}
