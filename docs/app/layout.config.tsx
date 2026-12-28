import type { BaseLayoutProps } from "fumadocs-ui/layouts/shared";
import { GitHubIcon } from "@/components/github-icon";
import { docsTitle, isWorkbench } from "@/lib/docs/site";

const docsSwitch = {
  text: isWorkbench ? "GDSuite Docs" : "Workbench Docs",
  url: isWorkbench
    ? "https://q-rault.github.io/gdsuite/"
    : "https://q-rault.github.io/gdsuite-workbench/",
  external: true,
};

export const baseOptions: BaseLayoutProps = {
  nav: {
    title: docsTitle,
  },
  links: [
    ...(isWorkbench || process.env.DOCS_WORKBENCH_LINK !== 'false' ? [docsSwitch] : []),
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
