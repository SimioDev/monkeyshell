import * as Tabs from '@radix-ui/react-tabs';
import CopyButton from './CopyButton';

const REL = ['tar xzf monkeyshell-*-x86_64-linux.tar.gz', 'cd monkeyshell-*-x86_64-linux', './install.sh'];
const SRC = ['git clone https://github.com/SimioDev/monkeyshell.git', 'cd monkeyshell', './install.sh'];

type Ui = Record<string, string>;
type CopyUi = { copy: string; copied: string; announce: string };
function Cmd({ lines, label, copyUi }: { lines: string[]; label: string; copyUi: CopyUi }) {
  return (
    <div className="cmd">
      <pre><code>{lines.map((l) => (<span key={l} style={{ display: 'block' }}><span className="pr">$</span>{l}</span>))}</code></pre>
      <CopyButton text={lines.join('\n')} label={label} ui={copyUi} />
    </div>
  );
}

export default function InstallTabs({ ui, copyUi }: { ui: Ui; copyUi: CopyUi }) {
  return (
    <Tabs.Root defaultValue="release">
      <Tabs.List className="tablist" aria-label={ui.method}>
        <Tabs.Trigger value="release">{ui.tabRelease}</Tabs.Trigger>
        <Tabs.Trigger value="source">{ui.tabSource}</Tabs.Trigger>
      </Tabs.List>
      <Tabs.Content value="release" className="tabpanel">
        <p dangerouslySetInnerHTML={{ __html: ui.release }} />
        <Cmd lines={REL} label={ui.copyRelease} copyUi={copyUi} />
      </Tabs.Content>
      <Tabs.Content value="source" className="tabpanel">
        <p>{ui.source}</p>
        <Cmd lines={SRC} label={ui.copySource} copyUi={copyUi} />
      </Tabs.Content>
    </Tabs.Root>
  );
}
