resource_transform "labeled" {
  resource_type_pattern = "example_resource"

  merge {
    provisioner "local-exec" {
      command = ""
    }
  }
}

resource "example_resource" "example" {}
