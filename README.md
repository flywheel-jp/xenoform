# Xenoform

Xenoform is a preprocessor for [terraform](https://developer.hashicorp.com/terraform) (or
[OpenTofu](https://opentofu.org)). By introducing some syntax extensions (explained below),
xenoform provides better developer experience for your terraform projects.

Xenoform syntax is a superset of the original terraform syntax (to be precise,
[HCL2](https://github.com/hashicorp/hcl) syntax); input is converted into normal terraform
code. Thus it's fairly simple to introduce xenoform into your terraform workflow.

## Supported features and motivations

See also `tests/success/all_features.in.tf` for a usage example.

### Variables with narrower scopes

- Motivation
  - Terraform `locals` block introduces module-local variables. Sometimes we want
    file-local or block-local variables.
- Example:

  ```tf
  flocals { # define file locals
    x = 1
  }

  resource "someprovider_someresource" "xxx" {
    for_each = toset(["aaa", "bbb"])

    blocals { # define variables that reside only in the current resource/module block
      foo = "xxx_${each.value}"
    }

    arg1 = flocal.x   # expanded to `local.flocal_filename_x`
    arg2 = blocal.foo # expanded to `"xxx_${each.value}"`
  }
  ```

- Note:
  - `flocals` are implemented as simple name mangling: `flocals` block is
    converted to `locals` block with a file-specific variable name prefix.
  - `blocals` are implemented by term rewriting. `blocal.var_name` is replaced with the
    right hand side of the `blocals` variable. Therefore, in a `resource`/`module` with
    `for_each`, `each` can be used in the right hand side of `blocals` variables.

### Macros

- Motivation
  - Terraform does not support custom functions in the HCL2 source files.
    - [Provider-defined functions](https://developer.hashicorp.com/terraform/plugin/framework/functions/concepts)
      is possible but it's somewhat tedious to define small utilities in Go.
    - Pure-HCL2 way to reuse an expression is to define a
      [terraform module](https://developer.hashicorp.com/terraform/tutorials/modules),
      but it's syntactically heavy on the calling side.
- Example

  ```tf
  macro "hoge" "x" "y" { # define a macro named `hoge` that receives 2 arguments
    x2     = x + 1
    y2     = y + 2
    return = x2 * y2 # the last block attribute must be `return`
  }

  locals {
    use_hoge = macro::hoge(5, 10) # expanded to `((5 + 1) * (10 + 2))`
  }
  ```

### Including macros defined in other files

- Include from code: By adding the following you can use macros defined in `another_file.in.tf`.

  ```tf
  macro_include {
    source = "./another_file.in.tf"
  }
  ```

- Include from command line: You can instead pass `--macro-prelude another_file.in.tf`
  in order to use macros defined in the file.

### Predefined macros

#### Xenoform macro library

- Xenoform CLI comes with a library of utility macros.
  They are automatically included and are available in all xenoform code.
  See [macro_lib.in.tf](https://github.com/flywheel-jp/xenoform/blob/main/src/macro_lib.in.tf)
  and the comments on `macro` blocks for the details of available macros.

#### `pipeline` macro

- Motivation
  - Large complex expressions such as nested for-expressions are hard to read. We can
    somewhat improve the readability by introducing locals for each step of the complex
    expression. But the locals could then be a source of confusions.
  - We want to construct complex expressions from multiple steps as "lambda" expressions
    and pour the result of one step into the next step.
- Example:

  ```tf
  locals {
    # Expanded to `join(", ", [for x in concat([1, 2, 3], [4, 5]) : x + 1])` with some extra parens/spaces
    use_pipeline = macro::pipeline(
      [1, 2, 3],            # 1st step (just an expression).
      concat(_, [4, 5]),    # 2nd step (expression with a placeholder). `_` is replaced by the result of the 1st step.
      [for x in _ : x + 1], # 3rd step (expression with a placeholder). `_` is replaced by the result of the 2nd step.
      join(", ", _),        # Last step (expression with a placeholder). `_` is replaced by the result of the 3rd step.
    )
  }
  ```

- Note: `pipeline` macro is a special macro implemented in the preprocessor, i.e., it's not a
  macro defined using `macro` block. It takes a variable number of arguments (at least 1).

#### `bind` macro

- Motivation
  - To enable code reuse with macros that look like higher-order functions.
    - Sometimes you need to write terraform expressions that are almost the same but slightly
      different in a small part of the expression. To facilitate code reuse, it'd be nice to
      "inject" the different part of the code from the macro calling side.
- Example:

  ```tf
  locals {
    # Expanded to `10 + 20` with some extra parens/spaces
    use_bind = macro::bind(_1 + _2, 10, 20)
  }
  ```

  First argument passed to `macro::bind()` is an expression containing placeholder variables
  such as `_1` and `_2`. `macro::bind()` binds the remaining arguments to the placeholder
  variables. In this example, `10` is bound to `_1`, and `20` to `_2`.

  `macro::bind()` is not expected to be called in normal terraform code; it's useful when
  you are writing reusable macros. `macro::bind()` can be used as an invocation of the
  function-like expression injected from the caller side.

  ```tf
  macro "mymap" "arr" "f" {
    return = [for e in arr : macro::bind(f, e)]
  }

  locals {
    # Expanded to `[for e in [1, 2, 3] : e * 2]` with some extra parens/spaces
    use_mymap = macro::mymap([1, 2, 3], _1 * 2)
  }
  ```

- Note: `bind` macro is a special macro implemented in the preprocessor, i.e., it's not a
  macro defined using `macro` block. It takes a variable number of arguments (at least 1).

### Resource transforms

- Motivation
  - Applying the same change to every resource of a given type can require repetitive
    boilerplate. A `resource_transform` declaratively patches matching resources while
    keeping the original resource definitions unchanged.
  - Compared with wrapping resources in a Terraform module, resource transforms:
    - keep existing resource blocks unchanged and require no module variables, outputs,
      or other forwarding boilerplate;
    - can apply to every matching resource block without omission when loaded before
      the target source, for example as a prelude;
    - can extend behavior across multiple resource types.
- Example:

  ```tf
  resource_transform "add_terraform_label_to_k8s_objects" {
    resource_type_pattern          = "kubernetes_*"
    exclude_resource_type_patterns = ["kubernetes_manifest"]

    delete_paths = [
      "legacy_argument",
      "metadata.legacy_annotation",
    ]

    merge {
      metadata {
        annotations = merge(coalesce(metadata.annotations, {}), {
          terraform = "path/to/terraform/module"
        })
      }
    }
  }

  # xenoform: ignore resource_transform "add_terraform_label_to_k8s_objects"
  resource "kubernetes_namespace_v1" "legacy" {
    # This resource is excluded from the named transform.
  }
  ```

- The first block label is a required name that uniquely identifies the transform.
  `resource_type_pattern` selects resource types, with `*` matching any sequence of
  characters. The optional `exclude_resource_type_patterns` takes precedence over this
  inclusive pattern and matches resource types.
- `delete_paths` must contain at least one path, or `merge` must be present and nonempty.
- A comment of the form `# xenoform: ignore resource_transform "name"` attached to a
  resource excludes that resource from the named transform. Repeat the comment to ignore
  multiple transforms. Referring to an unknown transform name is an error. Ignore
  comments are preserved in the generated code.
- `delete_paths` is an optional list of dot-separated paths to arguments or singleton
  blocks to delete. Deleting a nonexistent path is a no-op. The paths are deleted before
  applying the merge patch.
- Attributes and singleton nested blocks in `merge` are patches that are merged into
  each matching `resource` block. Arguments and blocks not mentioned by `delete_paths`
  or `merge` are preserved. When the same argument is set by multiple transforms, the
  later transform wins.
- In merge expressions, a bare name refers to the input resource's argument or block,
  not to the value being created. For example, the right-hand side `metadata.annotations`
  above refers to the original annotations. References with an existing namespace, such
  as `var.foo`, `local.foo`, and `each.value`, keep their usual meanings. A reference to
  an argument or block absent from the input evaluates to `null`. Use `coalesce()` to
  fall back to another value, as in the example above, which uses `{}` when the
  annotations are absent, including when the `metadata` block itself is absent.
- Transforms operate on source expressions, not evaluated Terraform values. All matching
  transforms are applied sequentially in definition order, and each transform receives
  the previous transform's output.
- `resource_transform` blocks are removed from the generated code. Each transformed
  resource contains comments immediately after its opening brace, naming the transforms
  applied to it in application order.
- Limitations:
  - Merge patches and nested deletion paths support only literal singleton blocks.
    Repeated, labeled, and `dynamic` blocks cannot be patched or traversed, although
    unmentioned blocks are preserved.
  - Ignore comments cannot select individual instances produced by `count` or `for_each`;
    ignoring a transform for their resource block ignores it for all their instances.
  - A nested block patch does not transform arguments written in object expression form
    into blocks. Patch such arguments at the top level instead, subject to the provider's
    accepted syntax.

### Assertion

- Motivation
  - Terraform does not directly support `assert` functionality in other languages.
    Validating if an expected precondition is met before executing plan/apply is useful
    for catching issues earlier.
  - Terraform does offer multiple ways to [validate configurations](https://developer.hashicorp.com/terraform/language/validate),
    but there's currently no support for assertions that (a) does not belong to a specific resource,
    data source or module, and (b) raises an error before making any action.
  - `assert` block is introduced to cover such needs.
- Example:

  ```tf
  assert "string_not_equal" {
    condition = "an expression that should" == "evaluate to true but actually false"
  }
  ```

  is expanded to a local and causes a plan-time error.


- Note:
  - An `assert` block is expanded to a `locals` with a conditional (ternary) expression
    that raises an error only when the condition evaluates to `false`. To raise an error
    we use [`tobool()`](https://developer.hashicorp.com/terraform/language/functions/tobool)
    function (as a workaround), but the type conversion itself is not relevant; look into
    the string passed to `toobool()`.

## Caveats

- Some of code editor features (e.g. language server protocol) for terraform won't work.
- Xenoform outputs may contain extra parenthesis, whitespace and newline characters.
  Xenoform itself does not try to prettify the output; when you want to remove extra
  whitespaces use `terraform fmt`. It also means that line numbers are not preserved.
  Be careful when you see line numbers in error/warning messages by terraform or other tools.
- Macro bodies are expanded at call site. If a macro body contains variable references
  such as `local.foo` and `flocal.bar` and the macro resides in another directory/file,
  the variables cannot be resolved from the call site.
  - Note: You can define a 0-arg macro as a preprocess-time constant.
- Code comments are basically preserved so that static code analysis tools can use them
  (e.g. to suppress warnings of a tool). However, comments before xenoform-specific blocks
  (`macro`, `blocals` and `assert`) are removed together with the blocks.

Main developer : [@skirino](https://github.com/skirino)
