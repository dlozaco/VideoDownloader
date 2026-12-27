export default function VideoPreview({ embedUrl }) {
    return (
        <div className="screen">
            {embedUrl && (
                <iframe
                    src={embedUrl}
                    title="YouTube video preview"
                    allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share"
                    referrerPolicy="strict-origin-when-cross-origin"
                    allowFullScreen
                />
            )}
        </div>
    );
}
