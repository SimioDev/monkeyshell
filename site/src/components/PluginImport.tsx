import { useState } from 'react';
import * as Dialog from '@radix-ui/react-dialog';

type Ui = Record<string, string>;
type Step = 'idle' | 'trusted';

export default function PluginImport({ ui }: { ui: Ui }) {
  const [step, setStep] = useState<Step>('idle');
  const [open, setOpen] = useState(false);

  return (
    <div className="imp">
      <div className="imp-bar">
        <span>{ui.bar}</span>
        <em className="illus">{ui.illus}</em>
      </div>
      <div className="imp-body">
        {step === 'idle' ? (
          <div className="imp-drop">
            <p dangerouslySetInnerHTML={{ __html: ui.drop }} />
            <Dialog.Root open={open} onOpenChange={setOpen}>
              <Dialog.Trigger asChild>
                <button className="btn btn-ghost btn-sm" type="button">{ui.import}</button>
              </Dialog.Trigger>
              <Dialog.Portal>
                <Dialog.Overlay className="modal-ov" />
                <Dialog.Content className="modal" aria-describedby="rev-d">
                  <Dialog.Title asChild><h3>{ui.reviewTitle}</h3></Dialog.Title>
                  <Dialog.Description id="rev-d">{ui.reviewDesc}</Dialog.Description>
                  <ul>
                    <li><small>{ui.permissions}</small>read_selection, write_clipboard</li>
                    <li><small>{ui.command}</small>{ui.commandValue}</li>
                    <li><small>{ui.shortcut}</small>ctrl+shift+m</li>
                  </ul>
                  <div className="imp-actions">
                    <button className="btn btn-solid btn-sm" type="button" onClick={() => { setStep('trusted'); setOpen(false); }}>{ui.trust}</button>
                    <Dialog.Close asChild><button className="btn btn-ghost btn-sm" type="button">{ui.cancel}</button></Dialog.Close>
                  </div>
                </Dialog.Content>
              </Dialog.Portal>
            </Dialog.Root>
          </div>
        ) : (
          <div className="imp-row">
            <b>Copy as Markdown</b>
            <span className="on">{ui.enabled}</span>
            <span dangerouslySetInnerHTML={{ __html: ui.where }} />
            <div className="imp-actions">
              <button className="btn btn-ghost btn-sm" type="button" onClick={() => setStep('idle')}>{ui.resetIllus}</button>
            </div>
          </div>
        )}
      </div>
      <p className="imp-note" role="status" aria-live="polite">{step === 'idle' ? ui.noteIdle : ui.noteDone}</p>
    </div>
  );
}
