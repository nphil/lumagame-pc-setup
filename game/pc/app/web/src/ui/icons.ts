// Only the Lucide icons the page uses.
import arrowDownToLine from 'lucide-static/icons/arrow-down-to-line.svg?raw';
import bot from 'lucide-static/icons/bot.svg?raw';
import check from 'lucide-static/icons/check.svg?raw';
import circleCheck from 'lucide-static/icons/circle-check.svg?raw';
import clock from 'lucide-static/icons/clock.svg?raw';
import copy from 'lucide-static/icons/copy.svg?raw';
import cpu from 'lucide-static/icons/cpu.svg?raw';
import externalLink from 'lucide-static/icons/external-link.svg?raw';
import gamepad from 'lucide-static/icons/gamepad-2.svg?raw';
import gauge from 'lucide-static/icons/gauge.svg?raw';
import globe from 'lucide-static/icons/globe.svg?raw';
import layers from 'lucide-static/icons/layers.svg?raw';
import loader from 'lucide-static/icons/loader-circle.svg?raw';
import memory from 'lucide-static/icons/memory-stick.svg?raw';
import monitor from 'lucide-static/icons/monitor.svg?raw';
import monitorSmartphone from 'lucide-static/icons/monitor-smartphone.svg?raw';
import moon from 'lucide-static/icons/moon.svg?raw';
import plus from 'lucide-static/icons/plus.svg?raw';
import settings from 'lucide-static/icons/settings.svg?raw';
import shieldCheck from 'lucide-static/icons/shield-check.svg?raw';
import smartphone from 'lucide-static/icons/smartphone.svg?raw';
import sparkles from 'lucide-static/icons/sparkles.svg?raw';
import sun from 'lucide-static/icons/sun.svg?raw';
import thermometer from 'lucide-static/icons/thermometer.svg?raw';
import triangleAlert from 'lucide-static/icons/triangle-alert.svg?raw';
import tv from 'lucide-static/icons/tv.svg?raw';
import undo from 'lucide-static/icons/undo-2.svg?raw';
import wifiOff from 'lucide-static/icons/wifi-off.svg?raw';
import wrench from 'lucide-static/icons/wrench.svg?raw';
import x from 'lucide-static/icons/x.svg?raw';
import zap from 'lucide-static/icons/zap.svg?raw';

export const ICONS = {
  'arrow-down': arrowDownToLine,
  bot,
  check,
  'circle-check': circleCheck,
  clock,
  copy,
  cpu,
  'external-link': externalLink,
  gamepad,
  gauge,
  globe,
  layers,
  loader,
  memory,
  monitor,
  'monitor-smartphone': monitorSmartphone,
  moon,
  plus,
  settings,
  'shield-check': shieldCheck,
  smartphone,
  sparkles,
  sun,
  thermometer,
  warning: triangleAlert,
  tv,
  undo,
  'wifi-off': wifiOff,
  wrench,
  x,
  zap,
};
export type IconName = keyof typeof ICONS;

/** One glyph per part, the same wherever the part shows. */
const PART_ICONS: Record<string, IconName> = { stream: 'tv', frames: 'sparkles', scaling: 'zap', lumagame: 'gamepad', 'shader-store': 'memory', 'dark-desk': 'moon', driver: 'cpu', firmware: 'layers', game: 'gamepad' };
export const partIcon = (id: string, kind: string): IconName => PART_ICONS[id] ?? PART_ICONS[kind] ?? 'wrench';
