resource_transform "annotate" {
  resource_type_pattern          = "kubernetes_*"
  exclude_resource_type_patterns = ["kubernetes_manifest"]

  delete_paths = [
    "legacy_argument",
    "metadata.legacy_annotation",
    "obsolete",
    "absent.path",
  ]

  merge {
    enabled = coalesce(enabled, false)

    metadata {
      annotations = merge(coalesce(metadata.annotations, {}), {
        first = "yes"
      })
      owner = var.owner
    }
  }
}

resource_transform "extend_annotations" {
  resource_type_pattern          = "kubernetes_*"
  exclude_resource_type_patterns = ["kubernetes_manifest"]

  merge {
    metadata {
      annotations = merge(metadata.annotations, {
        second = local.second
      })
    }
  }
}

resource_transform "delete_only" {
  resource_type_pattern = "empty_example"
  delete_paths          = ["obsolete"]
}

resource "kubernetes_namespace_v1" "example" {
  legacy_argument = "delete me"
  enabled         = true
  untouched       = each.value

  metadata {
    annotations = {
      team = "platform"
    }
    legacy_annotation = "delete me"
    name              = "example"
  }

  lifecycle {
    create_before_destroy = true
  }
}

# New singleton blocks are supported.
resource "kubernetes_namespace_v1" "created" {
  metadata {
    name = "created"
  }

  obsolete {
    value = true
  }
}

# xenoform: ignore resource_transform "annotate"
# xenoform: ignore resource_transform "extend_annotations"
resource "kubernetes_namespace_v1" "ignored" {
  metadata {
    name = "ignored"
  }
}

resource "kubernetes_manifest" "excluded" {
  manifest = {}
}

resource "other_resource" "excluded" {
  metadata {
    name = "other"
  }
}

# Only skip the first transform; the second remains applicable.
# xenoform: ignore resource_transform "annotate"
resource "kubernetes_namespace_v1" "partially_ignored" {
  metadata {
    name = "partially ignored"
  }
}

resource "kubernetes_namespace_v1" "no_metadata" {
  name = "no metadata"
}

resource "empty_example" "example" {
  obsolete {}
}
