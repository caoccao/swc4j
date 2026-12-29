/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.function.*;

/**
 * Utility class for ArrayList operations similar to JavaScript Array methods.
 */
public final class ArrayListApiUtils {
    private ArrayListApiUtils() {
        // Prevent instantiation
    }

    /**
     * Convert ArrayList to locale-specific string representation.
     * JavaScript equivalent: arr.toLocaleString()
     * JavaScript arrays use comma-separated values with locale-specific formatting: "1,2,3"
     * Note: This implementation uses the default locale for formatting.
     * Future enhancement: Support custom locale parameter.
     *
     * @param list the ArrayList to convert
     * @return the locale-specific string representation (comma-separated values)
     */
    public static String arrayToLocaleString(List<?> list) {
        // Future enhancement: use locale-specific formatting for numbers and dates
        return join(list, ",");
    }

    /**
     * Convert ArrayList to string representation.
     * JavaScript equivalent: arr.toString()
     * JavaScript arrays use comma-separated values without brackets: "1,2,3"
     * This differs from Java's ArrayList.toString() which returns "[1, 2, 3]"
     *
     * @param list the ArrayList to convert
     * @return the string representation (comma-separated values)
     */
    public static String arrayToString(List<?> list) {
        // JavaScript's toString() is equivalent to join(",")
        return join(list, ",");
    }

    /**
     * JavaScript's Array.concat.
     *
     * @param list  the list
     * @param items the arguments, whose lists are replaced by their elements
     * @return the new list
     */
    public static ArrayList<Object> concat(List<?> list, Object[] items) {
        ArrayList<Object> result = new ArrayList<>(list);
        for (Object item : items) {
            if (item instanceof List<?> itemList) {
                result.addAll(itemList);
            } else if (item != null && item.getClass().isArray()) {
                result.addAll(ArrayStaticApiUtils.from(item));
            } else {
                result.add(item);
            }
        }
        return result;
    }

    /**
     * Copy part of ArrayList to another location within the same ArrayList.
     * JavaScript equivalent: arr.copyWithin(target, start)
     *
     * @param list   the ArrayList to modify (mutated in place)
     * @param target the index at which to copy the sequence to (negative values count from end)
     * @param start  the beginning index to start copying from (negative values count from end)
     * @return the modified ArrayList (same reference as input)
     */
    public static List<Object> copyWithin(List<Object> list, int target, int start) {
        return copyWithin(list, target, start, list == null ? 0 : list.size());
    }

    /**
     * Copy part of ArrayList to another location within the same ArrayList.
     * JavaScript equivalent: arr.copyWithin(target, start, end)
     *
     * @param list   the ArrayList to modify (mutated in place)
     * @param target the index at which to copy the sequence to (negative values count from end)
     * @param start  the beginning index to start copying from (negative values count from end)
     * @param end    the ending index to stop copying from (exclusive, negative values count from end)
     * @return the modified ArrayList (same reference as input)
     */
    @SuppressWarnings("unchecked")
    public static List<Object> copyWithin(List<Object> list, int target, int start, int end) {
        if (list == null || list.isEmpty()) {
            return list;
        }

        int length = list.size();

        // Handle negative indices
        int actualTarget = target < 0 ? Math.max(0, length + target) : Math.min(target, length);
        int actualStart = start < 0 ? Math.max(0, length + start) : Math.min(start, length);
        int actualEnd = end < 0 ? Math.max(0, length + end) : Math.min(end, length);

        // Calculate copy length
        int copyLength = Math.min(actualEnd - actualStart, length - actualTarget);

        if (copyLength <= 0) {
            return list;
        }

        // Copy elements to temporary list to avoid overwriting during copy
        ArrayList<Object> temp = new ArrayList<>();
        for (int i = 0; i < copyLength; i++) {
            temp.add(list.get(actualStart + i));
        }

        // Write elements to target position
        for (int i = 0; i < copyLength; i++) {
            list.set(actualTarget + i, temp.get(i));
        }

        return list;
    }

    /**
     * The default comparator of {@code Array.prototype.sort}: elements are compared as strings,
     * and undefined (null here) sorts last.
     * <p>
     * This is what JavaScript does for a plain array, which is why {@code [10, 9, 1].sort()}
     * evaluates to {@code [1, 10, 9]}. Java arrays of a primitive element type behave like a
     * JavaScript TypedArray instead and are sorted numerically by
     * {@link ArrayApiUtils#sort(int[])} and its siblings.
     *
     * @return the default JavaScript sort comparator
     */
    public static Comparator<Object> defaultComparator() {
        return (o1, o2) -> {
            if (o1 == null && o2 == null) {
                return 0;
            }
            if (o1 == null) {
                return 1;
            }
            if (o2 == null) {
                return -1;
            }
            return o1.toString().compareTo(o2.toString());
        };
    }

    /**
     * Returns the element at the given index, or null when the index is out of range.
     * <p>
     * Destructuring treats a missing element as undefined, which is what the null stands for here,
     * so that a pattern default can be applied.
     *
     * @param list  the list
     * @param index the index of the element
     * @return the element, or null when there is none
     */
    public static Object elementAt(List<?> list, int index) {
        if (list == null || index < 0 || index >= list.size()) {
            return null;
        }
        return list.get(index);
    }

    /**
     * Return an ArrayList of index-value pairs from the ArrayList.
     * JavaScript equivalent: arr.entries()
     *
     * @param list the ArrayList to get entries from
     * @return a new ArrayList containing [index, value] pairs
     */
    public static ArrayList<Object> entries(List<?> list) {
        ArrayList<Object> result = new ArrayList<>();
        if (list == null) {
            return result;
        }
        for (int i = 0; i < list.size(); i++) {
            ArrayList<Object> entry = new ArrayList<>(2);
            entry.add(i);
            entry.add(list.get(i));
            result.add(entry);
        }
        return result;
    }

    /**
     * JavaScript's Array.every. Like all methods with a callback, it visits the elements that the list has at the
     * start, and sees changes of the callback.
     *
     * @param list     the list
     * @param callback the callback
     * @return true if the callback accepts all elements
     */
    public static boolean every(List<?> list, ArrayCallback callback) {
        for (int i = 0, length = list.size(); i < Math.min(length, list.size()); i++) {
            if (!TruthinessApiUtils.isTruthy(callback.call(list.get(i), i, list))) {
                return false;
            }
        }
        return true;
    }

    /**
     * Fill all or part of an ArrayList with a static value.
     * JavaScript equivalent: arr.fill(value, start, end)
     *
     * @param list  the ArrayList to modify (mutated in place)
     * @param value the value to fill
     * @param start the beginning index (inclusive), negative values count from end
     * @param end   the ending index (exclusive), negative values count from end
     * @return the modified ArrayList (same reference as input)
     */
    @SuppressWarnings("unchecked")
    public static List<Object> fill(List<Object> list, Object value, int start, int end) {
        if (list == null || list.isEmpty()) {
            return list;
        }

        int length = list.size();

        // Handle negative indices
        int actualStart = start < 0 ? Math.max(0, length + start) : Math.min(start, length);
        int actualEnd = end < 0 ? Math.max(0, length + end) : Math.min(end, length);

        // Fill elements from start to end (exclusive)
        for (int i = actualStart; i < actualEnd; i++) {
            list.set(i, value);
        }

        return list;
    }

    /**
     * Fill entire ArrayList with a static value.
     * JavaScript equivalent: arr.fill(value)
     *
     * @param list  the ArrayList to modify (mutated in place)
     * @param value the value to fill
     * @return the modified ArrayList (same reference as input)
     */
    public static List<Object> fill(List<Object> list, Object value) {
        return fill(list, value, 0, list == null ? 0 : list.size());
    }

    /**
     * Fill ArrayList from start index to end with a static value.
     * JavaScript equivalent: arr.fill(value, start)
     *
     * @param list  the ArrayList to modify (mutated in place)
     * @param value the value to fill
     * @param start the beginning index (inclusive), negative values count from end
     * @return the modified ArrayList (same reference as input)
     */
    public static List<Object> fill(List<Object> list, Object value, int start) {
        return fill(list, value, start, list == null ? 0 : list.size());
    }

    /**
     * JavaScript's Array.filter.
     *
     * @param list     the list
     * @param callback the callback
     * @return a new list of the elements that the callback accepts
     */
    public static ArrayList<Object> filter(List<?> list, ArrayCallback callback) {
        ArrayList<Object> result = new ArrayList<>();
        for (int i = 0, length = list.size(); i < Math.min(length, list.size()); i++) {
            Object element = list.get(i);
            if (TruthinessApiUtils.isTruthy(callback.call(element, i, list))) {
                result.add(element);
            }
        }
        return result;
    }

    /**
     * JavaScript's Array.find.
     *
     * @param list     the list
     * @param callback the callback
     * @return the first element that the callback accepts, or null
     */
    public static Object find(List<?> list, ArrayCallback callback) {
        for (int i = 0, length = list.size(); i < length; i++) {
            Object element = get(list, i);
            if (TruthinessApiUtils.isTruthy(callback.call(element, i, list))) {
                return element;
            }
        }
        return null;
    }

    /**
     * JavaScript's Array.findIndex.
     *
     * @param list     the list
     * @param callback the callback
     * @return the index of the first element that the callback accepts, or -1
     */
    public static int findIndex(List<?> list, ArrayCallback callback) {
        for (int i = 0, length = list.size(); i < length; i++) {
            if (TruthinessApiUtils.isTruthy(callback.call(get(list, i), i, list))) {
                return i;
            }
        }
        return -1;
    }

    /**
     * Flatten nested arrays by a given depth.
     * JavaScript equivalent: arr.flat(depth)
     *
     * @param list  the ArrayList to flatten
     * @param depth the depth level specifying how deep a nested array structure should be flattened
     * @return a new ArrayList with all nested arrays flattened to the specified depth
     */
    public static ArrayList<Object> flat(List<?> list, int depth) {
        ArrayList<Object> result = new ArrayList<>();
        if (list == null || depth < 0) {
            return result;
        }
        flattenInto(list, depth, result);
        return result;
    }

    /**
     * JavaScript's Array.flatMap.
     *
     * @param list     the list
     * @param callback the callback
     * @return a new list of the results, in which the elements replace a list
     */
    public static ArrayList<Object> flatMap(List<?> list, ArrayCallback callback) {
        ArrayList<Object> result = new ArrayList<>();
        for (Object element : map(list, callback)) {
            if (element instanceof List<?> elements) {
                result.addAll(elements);
            } else {
                result.add(element);
            }
        }
        return result;
    }

    private static void flattenInto(List<?> source, int depth, List<Object> target) {
        if (source == null) {
            return;
        }
        for (Object element : source) {
            if (depth > 0 && element instanceof List) {
                flattenInto((List<?>) element, depth - 1, target);
            } else {
                target.add(element);
            }
        }
    }

    /**
     * JavaScript's Array.forEach.
     *
     * @param list     the list
     * @param callback the callback
     */
    public static void forEach(List<?> list, ArrayCallback callback) {
        for (int i = 0, length = list.size(); i < Math.min(length, list.size()); i++) {
            callback.call(list.get(i), i, list);
        }
    }

    /**
     * Get an element.
     *
     * @param list  the list
     * @param index the index
     * @return the element, or null if there is none at the index
     */
    public static Object get(List<?> list, int index) {
        return index >= 0 && index < list.size() ? list.get(index) : null;
    }

    /**
     * JavaScript's Array.includes.
     *
     * @param list      the list
     * @param value     the value
     * @param fromIndex the index of the first element to compare, a negative one counts from the end
     * @return true if the list has the value
     */
    public static boolean includes(List<?> list, Object value, int fromIndex) {
        for (int i = toStartIndex(fromIndex, list.size()); i < list.size(); i++) {
            Object element = list.get(i);
            // Unlike indexOf, includes finds NaN
            if (Objects.equals(element, value) || NumberApiUtils.isEqual(element, value)) {
                return true;
            }
        }
        return false;
    }

    /**
     * JavaScript's Array.indexOf.
     *
     * @param list      the list
     * @param value     the value
     * @param fromIndex the index of the first element to compare, a negative one counts from the end
     * @return the first index of the value, or -1
     */
    public static int indexOf(List<?> list, Object value, int fromIndex) {
        for (int i = toStartIndex(fromIndex, list.size()); i < list.size(); i++) {
            if (NumberApiUtils.isEqual(list.get(i), value)) {
                return i;
            }
        }
        return -1;
    }

    /**
     * Join ArrayList elements into a string with the specified separator.
     * JavaScript equivalent: arr.join(separator)
     *
     * @param list      the ArrayList to join
     * @param separator the separator string (default is "," if null)
     * @return the joined string
     */
    public static String join(List<?> list, String separator) {
        if (list == null || list.isEmpty()) {
            return "";
        }

        // Use "," as default separator if not provided
        String sep = (separator != null) ? separator : ",";

        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < list.size(); i++) {
            if (i > 0) {
                sb.append(sep);
            }
            // JavaScript renders null and undefined as an empty string
            Object element = list.get(i);
            if (element != null) {
                sb.append(element);
            }
        }

        return sb.toString();
    }

    /**
     * Return an ArrayList of indices from the ArrayList.
     * JavaScript equivalent: arr.keys()
     *
     * @param list the ArrayList to get keys from
     * @return a new ArrayList containing all indices
     */
    public static ArrayList<Object> keys(List<?> list) {
        ArrayList<Object> result = new ArrayList<>();
        if (list == null) {
            return result;
        }
        for (int i = 0; i < list.size(); i++) {
            result.add(i);
        }
        return result;
    }

    /**
     * JavaScript's Array.lastIndexOf.
     *
     * @param list      the list
     * @param value     the value
     * @param fromIndex the index of the last element to compare, a negative one counts from the end
     * @return the last index of the value, or -1
     */
    public static int lastIndexOf(List<?> list, Object value, int fromIndex) {
        int start = fromIndex < 0 ? list.size() + fromIndex : Math.min(fromIndex, list.size() - 1);
        for (int i = start; i >= 0; i--) {
            if (NumberApiUtils.isEqual(list.get(i), value)) {
                return i;
            }
        }
        return -1;
    }

    /**
     * JavaScript's Array.map.
     *
     * @param list     the list
     * @param callback the callback
     * @return a new list of the results
     */
    public static ArrayList<Object> map(List<?> list, ArrayCallback callback) {
        ArrayList<Object> result = new ArrayList<>(list.size());
        for (int i = 0, length = list.size(); i < Math.min(length, list.size()); i++) {
            result.add(callback.call(list.get(i), i, list));
        }
        return result;
    }

    /**
     * Get the pair of the key and the value of a map entry.
     *
     * @param entry the map entry
     * @return the pair
     */
    public static List<Object> ofEntry(Map.Entry<?, ?> entry) {
        return Arrays.asList(entry.getKey(), entry.getValue());
    }

    /**
     * JavaScript's Array.pop.
     *
     * @param list the list
     * @return the removed last element, or null if the list is empty
     */
    public static Object pop(List<?> list) {
        return list.isEmpty() ? null : list.remove(list.size() - 1);
    }

    /**
     * JavaScript's Array.push.
     *
     * @param list  the list
     * @param items the new last elements
     * @return the new length
     */
    public static int push(List<Object> list, Object[] items) {
        Collections.addAll(list, items);
        return list.size();
    }

    /**
     * JavaScript's Array.reduce without an initial value.
     *
     * @param list     the list
     * @param callback the callback
     * @return the result
     */
    public static Object reduce(List<?> list, ArrayReducer callback) {
        if (list.isEmpty()) {
            throw new IllegalArgumentException("reduce() requires a non-empty array when no initial value is provided");
        }
        return reduce(list, callback, list.get(0), 1);
    }

    /**
     * JavaScript's Array.reduce with an initial value.
     *
     * @param list     the list
     * @param callback the callback
     * @param initial  the initial value
     * @return the result
     */
    public static Object reduce(List<?> list, ArrayReducer callback, Object initial) {
        return reduce(list, callback, initial, 0);
    }

    private static Object reduce(List<?> list, ArrayReducer callback, Object initial, int start) {
        Object accumulator = initial;
        for (int i = start, length = list.size(); i < Math.min(length, list.size()); i++) {
            accumulator = callback.call(accumulator, list.get(i), i, list);
        }
        return accumulator;
    }

    /**
     * JavaScript's Array.reduceRight without an initial value.
     *
     * @param list     the list
     * @param callback the callback
     * @return the result
     */
    public static Object reduceRight(List<?> list, ArrayReducer callback) {
        if (list.isEmpty()) {
            throw new IllegalArgumentException("reduceRight() requires a non-empty array when no initial value is provided");
        }
        return reduceRight(list, callback, list.get(list.size() - 1), list.size() - 2);
    }

    /**
     * JavaScript's Array.reduceRight with an initial value.
     *
     * @param list     the list
     * @param callback the callback
     * @param initial  the initial value
     * @return the result
     */
    public static Object reduceRight(List<?> list, ArrayReducer callback, Object initial) {
        return reduceRight(list, callback, initial, list.size() - 1);
    }

    private static Object reduceRight(List<?> list, ArrayReducer callback, Object initial, int start) {
        Object accumulator = initial;
        for (int i = start; i >= 0; i--) {
            if (i < list.size()) {
                accumulator = callback.call(accumulator, list.get(i), i, list);
            }
        }
        return accumulator;
    }

    /**
     * Copy the elements from an index to the end, as the rest element of a pattern does.
     *
     * @param list  the list
     * @param start the index of the first element
     * @return the copy, which is empty if there are no elements from the index on
     */
    public static ArrayList<Object> rest(List<?> list, int start) {
        return list == null || start >= list.size()
                ? new ArrayList<>()
                : new ArrayList<>(list.subList(start, list.size()));
    }

    /**
     * Set an element. A list that is too short grows with nulls.
     *
     * @param list  the list
     * @param index the index
     * @param value the element
     */
    public static void set(List<Object> list, int index, Object value) {
        if (index < list.size()) {
            list.set(index, value);
        } else {
            setLength(list, index);
            list.add(value);
        }
    }

    /**
     * Set the length of a list. The list loses its last elements or grows with nulls.
     *
     * @param list   the list
     * @param length the new length
     */
    public static void setLength(List<Object> list, int length) {
        if (length < 0) {
            throw new IllegalArgumentException("Invalid array length " + length);
        }
        if (length < list.size()) {
            list.subList(length, list.size()).clear();
        } else if (length > list.size()) {
            list.addAll(Collections.nCopies(length - list.size(), null));
        }
    }

    /**
     * JavaScript's Array.shift.
     *
     * @param list the list
     * @return the removed first element, or null if the list is empty
     */
    public static Object shift(List<?> list) {
        return list.isEmpty() ? null : list.remove(0);
    }

    /**
     * Extract a section of an ArrayList and return it as a new ArrayList.
     * JavaScript equivalent: arr.slice(start, end)
     *
     * @param list  the ArrayList to slice
     * @param start the beginning index (inclusive), negative values count from end
     * @param end   the ending index (exclusive), negative values count from end
     * @return a new ArrayList containing the extracted elements
     */
    @SuppressWarnings("unchecked")
    public static ArrayList<Object> slice(List<?> list, int start, int end) {
        if (list == null || list.isEmpty()) {
            return new ArrayList<>();
        }

        int length = list.size();

        // Handle negative indices
        int actualStart = start < 0 ? Math.max(0, length + start) : Math.min(start, length);
        int actualEnd = end < 0 ? Math.max(0, length + end) : Math.min(end, length);

        // If start >= end, return empty array
        if (actualStart >= actualEnd) {
            return new ArrayList<>();
        }

        // Create new ArrayList from subList
        return new ArrayList<>(list.subList(actualStart, actualEnd));
    }

    /**
     * JavaScript's Array.some.
     *
     * @param list     the list
     * @param callback the callback
     * @return true if the callback accepts an element
     */
    public static boolean some(List<?> list, ArrayCallback callback) {
        for (int i = 0, length = list.size(); i < Math.min(length, list.size()); i++) {
            if (TruthinessApiUtils.isTruthy(callback.call(list.get(i), i, list))) {
                return true;
            }
        }
        return false;
    }

    /**
     * JavaScript's Array.sort.
     *
     * @param list     the list
     * @param callback the comparison, or null for the default order
     * @return the list
     */
    public static List<Object> sort(List<Object> list, BiFunction<Object, Object, Object> callback) {
        list.sort(callback == null ? defaultComparator() : (left, right) -> {
            Object result = callback.apply(left, right);
            return result == null ? 0 : (int) Math.signum(((Number) result).doubleValue());
        });
        return list;
    }

    /**
     * Remove and/or insert elements at a specific position in an ArrayList.
     * JavaScript equivalent: arr.splice(start, deleteCount, ...items)
     *
     * @param list        the ArrayList to modify (mutated in place)
     * @param start       the beginning index, negative values count from end
     * @param deleteCount the number of elements to remove
     * @param items       the ArrayList of items to insert (can be null or empty)
     * @return a new ArrayList containing the removed elements
     */
    @SuppressWarnings("unchecked")
    public static ArrayList<Object> splice(List<Object> list, int start, int deleteCount, Object[] items) {
        if (list == null) {
            return new ArrayList<>();
        }

        int length = list.size();

        // Handle negative start index
        int actualStart = start < 0 ? Math.max(0, length + start) : Math.min(start, length);

        // Clamp deleteCount to valid range
        int actualDeleteCount = Math.max(0, Math.min(deleteCount, length - actualStart));

        // Collect removed elements
        ArrayList<Object> removed = new ArrayList<>();
        for (int i = 0; i < actualDeleteCount; i++) {
            removed.add(list.remove(actualStart));
        }

        // Insert new items at the position
        list.addAll(actualStart, Arrays.asList(items));

        return removed;
    }

    /**
     * Create a reversed copy of the ArrayList without modifying the original.
     * JavaScript equivalent: arr.toReversed() (ES2023)
     *
     * @param list the ArrayList to reverse
     * @return a new ArrayList with elements in reversed order
     */
    @SuppressWarnings("unchecked")
    public static ArrayList<Object> toReversed(List<?> list) {
        if (list == null || list.isEmpty()) {
            return new ArrayList<>();
        }

        // Create a copy of the list
        ArrayList<Object> result = new ArrayList<>(list);

        // Reverse the copy
        Collections.reverse(result);

        return result;
    }

    /**
     * JavaScript's Array.toSorted.
     *
     * @param list     the list
     * @param callback the comparison, or null for the default order
     * @return the new list
     */
    public static ArrayList<Object> toSorted(List<?> list, BiFunction<Object, Object, Object> callback) {
        ArrayList<Object> result = new ArrayList<>(list);
        sort(result, callback);
        return result;
    }

    /**
     * Create a copy of the ArrayList with elements removed and/or inserted.
     * JavaScript equivalent: arr.toSpliced(start, deleteCount, ...items) (ES2023)
     * This is the non-mutating version of splice() that returns the modified array.
     *
     * @param list        the ArrayList to copy
     * @param start       the beginning index, negative values count from end
     * @param deleteCount the number of elements to remove
     * @param items       the ArrayList of items to insert (can be null or empty)
     * @return a new ArrayList with the modifications applied
     */
    @SuppressWarnings("unchecked")
    public static ArrayList<Object> toSpliced(List<?> list, int start, int deleteCount, Object[] items) {
        if (list == null) {
            return new ArrayList<>();
        }

        // Create a copy of the list
        ArrayList<Object> result = new ArrayList<>(list);

        // Call splice on the copy (splice mutates and returns removed elements)
        splice(result, start, deleteCount, items);

        // Return the modified copy (not the removed elements)
        return result;
    }

    private static int toStartIndex(int index, int length) {
        return index < 0 ? Math.max(0, length + index) : index;
    }

    /**
     * JavaScript's Array.unshift.
     *
     * @param list  the list
     * @param items the new first elements
     * @return the new length
     */
    public static int unshift(List<Object> list, Object[] items) {
        list.addAll(0, Arrays.asList(items));
        return list.size();
    }

    /**
     * Return a shallow copy of all values from the ArrayList.
     * JavaScript equivalent: arr.values()
     *
     * @param list the ArrayList to get values from
     * @return a new ArrayList containing all values
     */
    public static ArrayList<Object> values(List<?> list) {
        ArrayList<Object> result = new ArrayList<>();
        if (list == null) {
            return result;
        }
        result.addAll(list);
        return result;
    }

    /**
     * Create a copy of the ArrayList with a single element changed.
     * JavaScript equivalent: arr.with(index, value) (ES2023)
     *
     * @param list  the ArrayList to copy
     * @param index the index to change (negative values count from end)
     * @param value the new value for the element
     * @return a new ArrayList with the element at index changed to value
     */
    @SuppressWarnings("unchecked")
    public static ArrayList<Object> with(List<?> list, int index, Object value) {
        if (list == null || list.isEmpty()) {
            return new ArrayList<>();
        }

        int length = list.size();

        // Handle negative indices
        int actualIndex = index < 0 ? length + index : index;

        // Check bounds
        if (actualIndex < 0 || actualIndex >= length) {
            // JavaScript throws RangeError for out of bounds
            // We'll return a copy without modification for now
            return new ArrayList<>(list);
        }

        // Create a copy of the list
        ArrayList<Object> result = new ArrayList<>(list);

        // Set the element at the specified index
        result.set(actualIndex, value);

        return result;
    }
}
