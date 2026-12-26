import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { base, origin, repository, sidebar } from './src/guide.mjs';
import { engineeringFiles } from './assemble.mjs';
import { publicApi } from './rustdoc.mjs';
import sitemap from '@astrojs/sitemap';
import { chapters } from './src/chapters.mjs';

export default defineConfig({
  site: origin,
  base,
  trailingSlash: 'always',
  integrations: [engineeringFiles(),
    sitemap({
      filter: url => !url.startsWith(`${origin}${base}reference/`) || url.endsWith('/reference/'),
      customPages: chapters.map(c => origin + base + c.path),
    }), starlight({
    title: 'Open Control Engine',
    description: 'Run and test building control sequences from the terminal or inside a Rust host.',
    social: [{ icon: 'github', label: 'GitHub', href: repository }],
    logo: { src: './src/mark.svg' },
    favicon: '/mark.svg',
    sidebar,
    // Deep Rust indentation otherwise leaves no room to wrap at phone widths.
    // One set of code colours serves the light theme and high contrast, which asks for 7 to 1.
    expressiveCode: { defaultProps: { wrap: true, preserveIndent: false }, minSyntaxHighlightingColorContrast: 7 },
    customCss: ['./src/theme/theme.css', './src/guide.css'],
    components: {
      Hero: './src/Welcome.astro', Footer: './src/Footer.astro', Banner: './src/Banner.astro',
      Search: './src/Search.astro',
    },
  }), publicApi()],
});
