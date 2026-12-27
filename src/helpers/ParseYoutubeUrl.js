
function getYoutubeEmbedUrl(url) {
    if (!url) return "";

    const patterns = [
        /(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/shorts\/)([a-zA-Z0-9_-]{11})/,
        /youtube\.com\/embed\/([a-zA-Z0-9_-]{11})/
    ];

    for (const pattern of patterns) {
        const match = url.match(pattern);
        if (match?.[1]) {
            return `https://www.youtube.com/embed/${match[1]}?vq=hd1080`;
        }
    }

    return "";
}

// Returns a full https link, or "" when the text is not a YouTube video link.
function normalizeYoutubeUrl(text) {
    const trimmed = text.trim();
    if (!trimmed) return "";

    const withProtocol = /^https?:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;

    try {
        const { href } = new URL(withProtocol);
        return getYoutubeEmbedUrl(href) ? href : "";
    } catch {
        return "";
    }
}

export { getYoutubeEmbedUrl, normalizeYoutubeUrl };