function formatSpeed(bytesPerSecond) {
    const megabytes = bytesPerSecond / 1_000_000;
    if (megabytes >= 1) {
        return `${megabytes.toFixed(1)} MB/s`;
    }
    return `${Math.round(bytesPerSecond / 1000)} KB/s`;
}

function formatTimeLeft(seconds) {
    if (seconds < 60) {
        return `${Math.max(1, Math.round(seconds))} s left`;
    }

    const minutes = Math.round(seconds / 60);
    if (minutes < 60) {
        return `${minutes} min left`;
    }
    return `${Math.floor(minutes / 60)} h ${minutes % 60} min left`;
}

function getLabel(progress, isCancelling) {
    if (isCancelling) return "Cancelling…";
    if (!progress) return "Getting the video…";
    if (progress.phase === "processing") return "Finishing the file…";
    if (progress.percent === null) return "Downloading…";
    return `${Math.floor(progress.percent)}%`;
}

// progress is null until the first bytes arrive. After that it is
// { phase, percent, speed, eta }, where the last three can be null.
export default function DownloadProgress({ progress, isCancelling, onCancel }) {
    const percent = progress?.percent ?? 0;
    const label = getLabel(progress, isCancelling);

    const details = [];
    if (progress?.speed) details.push(formatSpeed(progress.speed));
    if (progress?.speed && progress.eta !== null) details.push(formatTimeLeft(progress.eta));

    return (
        <div className="progress">
            <div
                className="progress-bar"
                role="progressbar"
                aria-label="Download progress"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={progress?.percent == null ? undefined : Math.floor(percent)}
                aria-valuetext={label}
            >
                <span>{label}</span>
                {/* Same label in white, uncovered as the bar fills up */}
                <span
                    className="progress-fill"
                    style={{ clipPath: `inset(0 ${100 - percent}% 0 0)` }}
                >
                    {label}
                </span>
            </div>

            <button
                type="button"
                className="cancel-button"
                onClick={onCancel}
                disabled={isCancelling}
            >
                Cancel
            </button>

            <p className="progress-details">{!isCancelling && details.join(", ")}</p>
        </div>
    );
}
