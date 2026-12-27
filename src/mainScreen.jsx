import { useState } from "react";
import "./App.css";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import FormatSelector from "./components/FormatSelector";
import VideoPreview from "./components/VideoPreview";
import DropMark from "./components/DropMark";
import { getYoutubeEmbedUrl, normalizeYoutubeUrl } from "./helpers/ParseYoutubeUrl";

export default function MainScreen() {
    const [youtubeUrl, setYoutubeUrl] = useState("");
    const [downloadFormat, setDownloadFormat] = useState("mp4");
    const [downloadQuality, setDownloadQuality] = useState("1080");
    const [showLinkError, setShowLinkError] = useState(false);

    // idle | downloading | done | error
    const [status, setStatus] = useState("idle");
    const [errorMessage, setErrorMessage] = useState("");
    const [downloadFolder, setDownloadFolder] = useState("");

    const isDownloading = status === "downloading";
    const videoUrl = normalizeYoutubeUrl(youtubeUrl);
    const embedUrl = getYoutubeEmbedUrl(videoUrl);

    const handleUrlChange = (e) => {
        setYoutubeUrl(e.target.value);
        setShowLinkError(false);
        setStatus("idle");
    };

    const handleFormatChange = ({ format, quality }) => {
        setDownloadFormat(format);
        if (quality) {
            setDownloadQuality(quality);
        }
    };

    const handleSubmit = async (e) => {
        e.preventDefault();

        if (!videoUrl) {
            setShowLinkError(true);
            return;
        }

        try {
            const selectedFolder = await open({
                directory: true,
                multiple: false,
                title: "Choose where to save it",
            });

            if (!selectedFolder) {
                return;
            }

            setErrorMessage("");
            setStatus("downloading");

            await invoke("descargar_video_cmd", {
                url: videoUrl,
                format: downloadFormat,
                quality: downloadQuality,
                videoPath: selectedFolder,
            });

            setDownloadFolder(selectedFolder);
            setYoutubeUrl("");
            setStatus("done");
        } catch (error) {
            console.error("Error in the download:", error);
            setErrorMessage(String(error));
            setStatus("error");
        }
    };

    const openDownloadFolder = async () => {
        try {
            await invoke("open_folder", { path: downloadFolder });
        } catch (e) {
            console.error("Failed to open folder:", e);
        }
    };

    return (
        <main className="layout">
            <section className="controls">
                <header className="masthead">
                    <h1>Video downloader</h1>
                    <p>by dlozaco</p>
                </header>

                <form className="download-form" onSubmit={handleSubmit} noValidate>
                    <div className="link">
                        <label htmlFor="youtube-url-input">YouTube link</label>
                        <input
                            id="youtube-url-input"
                            type="url"
                            name="youtubeUrl"
                            placeholder="youtube.com/watch?v="
                            value={youtubeUrl}
                            onChange={handleUrlChange}
                            disabled={isDownloading}
                            aria-invalid={showLinkError}
                            aria-describedby={showLinkError ? "link-error" : undefined}
                            autoComplete="off"
                            spellCheck={false}
                            autoFocus
                        />
                        {showLinkError && (
                            <p id="link-error" className="link-error" role="alert">
                                {youtubeUrl.trim()
                                    ? "That link doesn't lead to a YouTube video. Copy it again from the video page."
                                    : "Paste the link of the video you want to download."}
                            </p>
                        )}
                    </div>

                    <FormatSelector
                        format={downloadFormat}
                        quality={downloadQuality}
                        onChange={handleFormatChange}
                        disabled={isDownloading}
                    />

                    <button type="submit" className="download-button" disabled={isDownloading}>
                        {isDownloading ? "Downloading…" : "Download"}
                    </button>
                </form>

                <div className="outcome" role="status" aria-live="polite">
                    {isDownloading && <p>Long videos can take a few minutes.</p>}

                    {status === "done" && (
                        <>
                            <p className="outcome-title">Downloaded</p>
                            <p className="outcome-path" title={downloadFolder}>
                                {downloadFolder}
                            </p>
                            <button
                                type="button"
                                className="text-button"
                                onClick={openDownloadFolder}
                            >
                                Open folder
                            </button>
                        </>
                    )}

                    {status === "error" && (
                        <>
                            <p className="outcome-title is-error">The download failed</p>
                            <p className="outcome-detail">{errorMessage}</p>
                        </>
                    )}
                </div>
            </section>

            <aside className={`stage ${embedUrl ? "has-video" : ""}`} aria-label="Video preview">
                <VideoPreview embedUrl={embedUrl} />
                <DropMark status={status} />
            </aside>
        </main>
    );
}
