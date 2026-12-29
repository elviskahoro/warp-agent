package warp_macos

import (
	"context"
	"fmt"

	"dagger.io/dagger/core"
)

type WarpMacos struct {
	// Image the build runs on.
	BaseImageAddress string

	// +private
	Source *core.Directory
}

func New(
	ws *core.Workspace,
	// +default="alpine:3.21"
	baseImageAddress string,
) *WarpMacos {
	return &WarpMacos{
		BaseImageAddress: baseImageAddress,
		Source: ws.Directory("/", core.WorkspaceDirectoryOpts{
			Exclude: []string{"**/.git", "**/.dagger", "**/vendor"},
			Gitignore: true,
		}),
	}
}

// A container with the source mounted, ready to build on.
func (m *WarpMacos) Container() *core.Container {
	return core.NewContainer().
		From(m.BaseImageAddress).
		WithDirectory("/src", m.Source).
		WithWorkdir("/src")
}

// WorkspaceLayout verifies warp build scripts exist in the workspace.
//
// +check
func (m *WarpMacos) WorkspaceLayout(ctx context.Context) error {
	_, err := m.Container().
		WithExec([]string{"test", "-x", "/src/warp/script/run"}).
		Sync(ctx)
	if err != nil {
		return fmt.Errorf("warp/script/run missing or not executable: %w", err)
	}
	return nil
}

// MacosBuildGuide documents the macOS build entrypoints.
func (m *WarpMacos) MacosBuildGuide(ctx context.Context) (string, error) {
	return `Warp macOS .app (macOS host only):
  GHA or local: ./script/build_warp_macos.sh  (dagger check --warp-macos + host Xcode)
  Docs: docs/dagger-macos-build.md`, nil
}