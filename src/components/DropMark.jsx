// The app icon (an arrow dropping into a tray) drawn large, with the same
// diagonal cut the icon has. The cut runs along y = x, so whatever crosses it
// swaps colour. Each half is the same drawing clipped to one side of the line.
function Mark({ status }) {
    return (
        <>
            <path className="mark-tray" d="M32 160V216H208V160" />

            {status === "done" ? (
                <path className="mark-check" d="M62 92L106 136L182 52" pathLength="1" />
            ) : (
                <g clipPath="url(#above-tray-floor)">
                    <path className="mark-arrow" d="M98 8H142V92H184L120 172L56 92H98Z" />
                </g>
            )}
        </>
    );
}

export default function DropMark({ status }) {
    return (
        <div className={`drop is-${status}`} aria-hidden="true">
            <svg viewBox="0 0 240 240">
                <defs>
                    <clipPath id="cut-upper">
                        <path d="M-9000 -9000H9000V9000Z" />
                    </clipPath>
                    <clipPath id="cut-lower">
                        <path d="M-9000 -9000V9000H9000Z" />
                    </clipPath>
                    <clipPath id="above-tray-floor">
                        <rect x="-100" y="-9000" width="440" height="9200" />
                    </clipPath>
                </defs>

                <path className="field-lower" d="M-9000 -9000V9000H9000Z" />

                <g className="mark-upper" clipPath="url(#cut-upper)">
                    <Mark status={status} />
                </g>
                <g className="mark-lower" clipPath="url(#cut-lower)">
                    <Mark status={status} />
                </g>
            </svg>
        </div>
    );
}
