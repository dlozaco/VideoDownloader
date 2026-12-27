// Quality only exists for video, so format and quality are one single choice.
const options = [
  { id: "mp4-best", label: "Best quality", format: "mp4", quality: "best" },
  { id: "mp4-1080", label: "1080p", format: "mp4", quality: "1080" },
  { id: "mp4-720", label: "720p", format: "mp4", quality: "720" },
  { id: "mp3", label: "Audio only", format: "mp3" },
];

export default function FormatSelector({ format, quality, onChange, disabled }) {
  const selectedId = format === "mp3" ? "mp3" : `mp4-${quality}`;

  return (
    <fieldset className="choices" disabled={disabled}>
      <legend>Save as</legend>

      {options.map((option) => (
        <label key={option.id} className="choice">
          <input
            type="radio"
            name="download-format"
            value={option.id}
            checked={selectedId === option.id}
            onChange={() => onChange(option)}
          />
          <span className="choice-label">{option.label}</span>
          <span className="choice-format">{option.format.toUpperCase()}</span>
        </label>
      ))}
    </fieldset>
  );
}
