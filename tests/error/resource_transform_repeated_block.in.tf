resource_transform "repeated" {
  resource_type_pattern = "example_resource"

  merge {
    rule {
      value = true
    }
  }
}

resource "example_resource" "example" {
  rule {
    value = false
  }

  rule {
    value = false
  }
}
