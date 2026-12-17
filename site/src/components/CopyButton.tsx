import { useRef, useState } from 'react';

export default function CopyButton({ text, label, ui }: { text: string; label: string; ui: { copy: string; copied: string; announce: string } }) {
  const [done, setDone] = useState(false);
  const t = useRef(0);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    setDone(true);
    window.clearTimeout(t.current);
    t.current = window.setTimeout(() => setDone(false), 1800);
  };
  return (
    <>
      <button className="copy" type="button" data-done={done} aria-label={label} onClick={copy}>
        {done ? ui.copied : ui.copy}
      </button>
      <span className="vh" role="status" aria-live="polite">{done ? ui.announce : ''}</span>
    </>
  );
}
