type WaveformProps = {
  active: boolean;
};

export function Waveform({ active }: WaveformProps) {
  return (
    <span className={`waveform${active ? " is-active" : ""}`} aria-hidden="true">
      <span />
      <span />
      <span />
      <span />
    </span>
  );
}
