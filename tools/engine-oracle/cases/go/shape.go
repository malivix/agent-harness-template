// Package shape is written by hand; the right answers stand in shape.functions.
package shape

type Table[T any] struct{ rows []T }

func (t *Table[T]) Add(a int) int {
	if a > 1 && a < 9 || a == 20 {
		return 1
	} else if a == 3 {
		return 2
	} else {
		if a == 4 {
			return 3
		}
	}
	return 4
}

func assembly(a int) int

func arms(x any, c chan int) int {
	switch x {
	case 1, 2:
		return 1
	case 3:
		fallthrough
	default:
	}
	switch y := x.(type) {
	case int:
		return y
	case string:
	}
	select {
	case <-c:
	case c <- 1:
	}
	select {
	case <-c:
	default:
	}
	switch {
	}
	return 0
}

func loops(list []int) {
	for {
		for i := 0; ; i++ {
			for i < 3 {
				for range list {
				}
			}
		}
	}
}

func outer() func() int {
	add := func(a bool) int {
		if a {
			return 1
		}
		return 2
	}
	if add(true) > 1 {
		return func() int { return func() int { return 1 }() }
	}
	return nil
}
