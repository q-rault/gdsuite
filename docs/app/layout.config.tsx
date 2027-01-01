import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { GitHubIcon } from "@/components/github-icon";
import { docsTitle, product } from "@/lib/docs/site";

const docsSwitch = {
  text: product !== "gdsuite" ? "GDSuite Docs" : "Workbench Docs",
  url: product !== "gdsuite"
    ? "https://q-rault.github.io/gdsuite/"
    : "https://q-rault.github.io/gdsuite-workbench/",
  external: true,
};

export const baseOptions: BaseLayoutProps = {
  nav: {
    title: docsTitle,
  },
  links: [
    ...(product !== 'gdsuite' || process.env.DOCS_WORKBENCH_LINK !== 'false' ? [docsSwitch] : []),
    ...(product === 'gdsuite' && process.env.DOCS_ENGINE_LINK === 'true' ? [
      { text: 'Engine Docs', url: 'https://q-rault.github.io/gdsuite/engine/', external: true },
    ] : []),
    {
      type: "icon",
      text: "GitHub",
      label: "GitHub",
      url: "https://github.com/q-rault/gdsuite",
      external: true,
      icon: <GitHubIcon />,
    },
  ],
};
