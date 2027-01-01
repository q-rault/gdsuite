import type { Product } from './releases';

const selected = process.env.DOCS_PRODUCT;
export const product: Product = selected === 'workbench' || selected === 'engine' ? selected : 'gdsuite';
export const isToolchain = product === 'gdsuite';
export const productName = { gdsuite: 'GDSuite', workbench: 'GDSuite Workbench', engine: 'GDSuite Engine' }[product];
export const docsTitle = { gdsuite: 'GDSuite Docs', workbench: 'Workbench Docs', engine: 'GDSuite Engine' }[product];
export const description = {
  gdsuite: 'Format, lint, compile-check and test Godot projects.',
  workbench: 'Build GDSuite Workbench and edit your first Godot 4.8 project.',
  engine: 'An experimental Rust rewrite of the Godot game engine.',
}[product];
