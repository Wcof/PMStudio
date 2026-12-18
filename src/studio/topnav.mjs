import { el, box, btn, icon } from './elements.mjs';

export const brand = () =>
  box('brand', el('span', 'logo', icon('layers')), el('span', 'brand-name', 'PM Studio'));

export function globalTabs(active, { onWorkbench, onProjects }) {
  const tabs = el(
    'nav',
    { 'aria-label': '工作台导航', className: 'global-tabs' },
    btn('工作台', onWorkbench, 'nav-item', 'home'),
    btn('项目', onProjects, 'nav-item', 'folder'),
  );
  const buttons = tabs.querySelectorAll('button');
  if (buttons[0]) {
    if (active === 'workbench') buttons[0].setAttribute('aria-current', 'page');
    if (active === 'projects') buttons[1]?.setAttribute('aria-current', 'page');
  }
  return tabs;
}
