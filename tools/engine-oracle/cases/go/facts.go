package facts

import "fmt"
import (
	. "math"
	_ "embed"

	str "strings"
)

type Point struct {
	X int `json:"x"`
}
type Shape interface{ Area() int }
type Pair = [2]int
type Count int

func calls(p Point) {
	fmt.Println("a", 'b', 0x1F)
	str.NewReader("c").
		Len()
	(p.f)(1.5)
	list[0]()
	func() {}()
	_ = []byte(`raw`)
	_ = Count(2i)
	_ = true
}

func typeArguments() {
	each[int, string](1)
	str.Map[int, string]("d")
	one[int](2)
}
