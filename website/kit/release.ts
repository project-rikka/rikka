import { object, readWorkspaceJson, string } from "./json";
import { project } from "./project";

const RELEASE = "nix/dist/release.json";

export interface ComponentRelease {
  readonly version: string;
  readonly windowsDownload: string;
}

export function componentRelease(id: string): ComponentRelease {
  const components = object(
    readWorkspaceJson(RELEASE)["components"],
    `${RELEASE} components`,
  );
  const where = `${RELEASE} components.${id}`;
  const component = object(components[id], where);
  const version = string(component["version"], `${where}.version`);
  return {
    version,
    windowsDownload: `${project.repository}/releases/download/v${version}/rikka-${id}-${version}-windows-x86_64.zip`,
  };
}
