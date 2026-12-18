
resource "kubernetes_namespace_v1" "example" {
  # xenoform: applied resource_transform "annotate"
  # xenoform: applied resource_transform "extend_annotations"
  enabled         = coalesce(( true), false)
  untouched       = each.value

  metadata {
    annotations = merge(( merge(coalesce(({
      team = "platform"
}), {}), {
        first = "yes"
})), {
        second = local.second
})
    name              = "example"
      owner = var.owner
  }

  lifecycle {
    create_before_destroy = true
  }
}

# New singleton blocks are supported.
resource "kubernetes_namespace_v1" "created" {
  # xenoform: applied resource_transform "annotate"
  # xenoform: applied resource_transform "extend_annotations"
  metadata {
    name = "created"
      annotations = merge(( merge(coalesce((null), {}), {
        first = "yes"
})), {
        second = local.second
})
      owner = var.owner
  }
    enabled = coalesce((null), false)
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
  # xenoform: applied resource_transform "extend_annotations"
  metadata {
    name = "partially ignored"
      annotations = merge((null), {
        second = local.second
})
  }
}

resource "kubernetes_namespace_v1" "no_metadata" {
  # xenoform: applied resource_transform "annotate"
  # xenoform: applied resource_transform "extend_annotations"
  name = "no metadata"
    enabled = coalesce((null), false)

    metadata {
      annotations = merge(( merge(coalesce((null), {}), {
        first = "yes"
})), {
        second = local.second
})
      owner = var.owner
    }
}

resource "empty_example" "example" {
  # xenoform: applied resource_transform "delete_only"
}

