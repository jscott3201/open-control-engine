import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { base, origin, repository, sidebar } from './src/guide.mjs';

export default defineConfig({
  site: origin,
  base,
  trailingSlash: 'always',
  integrations: [starlight({
    title: 'Open Control Engine',
    description: 'Run and test building control sequences from the terminal or inside a Rust host.',
    social: [{ icon: 'github', label: 'GitHub', href: repository }],
    logo: { src: './src/mark.svg' },
    favicon: '/mark.svg',
    sidebar,
    // Deep Rust indentation otherwise leaves no room to wrap at phone widths.
    expressiveCode: { defaultProps: { wrap: true, preserveIndent: false } },
    customCss: ['./src/guide.css'],
    components: { Hero: './src/Welcome.astro', Footer: './src/Footer.astro' },
  })],
});
