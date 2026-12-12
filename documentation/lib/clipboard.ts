// Responsibility: Writes text to the clipboard with a legacy fallback.

/** Copies text with the async Clipboard API, falling back to a temporary
 *  textarea when it is unavailable or denied (insecure context, permissions
 *  policy). Resolves to whether the text reached the clipboard. */
export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    if (typeof document === "undefined") return false;
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    // 16px: iOS Safari zooms the page into a focused field set smaller.
    textarea.style.fontSize = "16px";
    document.body.appendChild(textarea);
    textarea.select();
    // iOS Safari's select() only moves the caret to the end; the explicit
    // range is what selects the text there, so the copy isn't empty.
    textarea.setSelectionRange(0, textarea.value.length);
    let copied = false;
    try {
      copied = document.execCommand("copy");
    } catch {
      copied = false;
    }
    document.body.removeChild(textarea);
    return copied;
  }
}
