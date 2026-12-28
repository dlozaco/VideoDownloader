
const VIDEO_ID = /^[a-zA-Z0-9_-]{11}$/;
const YOUTUBE_HOST = /^(?:(?:www|m|music)\.)?youtube(?:-nocookie)?\.com$/;
const VIDEO_PATH = /^\/(?:shorts|live|embed|v)\/([^/]+)/;

// Returns the id of the video, or "" when the link does not lead to one.
function getVideoId(url) {
    const { hostname, pathname, searchParams } = new URL(url);

    let id;
    if (/^(?:www\.)?youtu\.be$/.test(hostname)) {
        id = pathname.split("/")[1];
    } else if (YOUTUBE_HOST.test(hostname)) {
        id = pathname.match(VIDEO_PATH)?.[1] ?? searchParams.get("v");
    }

    return VIDEO_ID.test(id) ? id : "";
}

function getYoutubeEmbedUrl(url) {
    if (!url) return "";

    const id = getVideoId(url);
    return id ? `https://www.youtube.com/embed/${id}?vq=hd1080` : "";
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