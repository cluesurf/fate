import Lake
open Lake DSL

package «micro-kernel» where
  leanOptions := #[
    ⟨`linter.unusedVariables, true⟩,
    ⟨`weak.linter.unusedTactic, true⟩
  ]

@[default_target]
lean_lib «MicroKernel» where

lean_exe «fate-verify-lean» where
  root := `Main
