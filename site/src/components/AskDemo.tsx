import { useCallback, useEffect, useRef, useState } from 'react';

type Ui = Record<string, string>;
type Phase = 'idle' | 'sent' | 'done';

export default function AskDemo({ ui }: { ui: Ui }) {
  const ANSWER = ui.answer;
  const [phase, setPhase] = useState<Phase>('idle');
  const [text, setText] = useState('');
  const timer = useRef(0);
  const root = useRef<HTMLDivElement>(null);

  const reset = useCallback(() => {
    window.clearInterval(timer.current);
    setPhase('idle');
    setText('');
  }, []);

  const run = useCallback(() => {
    window.clearInterval(timer.current);
    setPhase('sent');
    setText('');
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduce) {
      setText(ANSWER);
      setPhase('done');
      return;
    }
    let i = 0;
    timer.current = window.setInterval(() => {
      i += 3;
      setText(ANSWER.slice(0, i));
      if (i >= ANSWER.length) {
        window.clearInterval(timer.current);
        setPhase('done');
      }
    }, 22);
  }, [ANSWER]);

  useEffect(() => {
    const on = () => run();
    window.addEventListener('ms:ask', on);
    return () => {
      window.removeEventListener('ms:ask', on);
      window.clearInterval(timer.current);
    };
  }, [run]);

  const stateText = phase === 'idle' ? ui.idle : phase === 'sent' ? ui.sent : ui.done;

  return (
    <div
      className="ask"
      ref={root}
      data-s={phase}
      role="group"
      aria-label={ui.label}
      onKeyDown={(e) => {
        if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'y') {
          e.preventDefault();
          run();
        }
      }}
    >
      <div className="ask-bar">
        <span className="dots" aria-hidden="true"><i /><i /><i /></span>
        <span>~/monkeyshell</span>
        <em className="illus">{ui.illus}</em>
      </div>
      <pre className="ask-term" aria-label={ui.termLabel}>
        <span className="pr">❯</span> <span className="w">cargo run -p monkeyshell</span>{'\n'}
        <span className="r">error[E0004]</span>: non-exhaustive patterns:{'\n'}
        {'  '}<mark>`KeyAction::OpenPalette` not covered</mark>{'\n'}
        {'   '}<span className="d">--&gt;</span> src/event_handler.rs:601:27
      </pre>
      <div className="ask-state" role="status" aria-live="polite">
        <span className="led" />
        <span>{stateText}</span>
      </div>
      {phase !== 'idle' && (
        <div className="ask-panel">
          <div className="ask-head"><b>Claude</b><span>haiku</span><span>{ui.tokens}</span><span>~0.01 USD</span></div>
          <p className="ask-ans">{text}{phase === 'sent' && <span className="cur" style={{ background: 'var(--color-glow)' }} />}</p>
        </div>
      )}
      <div className="ask-foot">
        <button className="btn btn-solid btn-sm" type="button" onClick={run}>
          {ui.button} <kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>Y</kbd>
        </button>
        {phase !== 'idle' && <button className="btn btn-ghost btn-sm" type="button" onClick={reset}>{ui.reset}</button>}
      </div>
    </div>
  );
}
