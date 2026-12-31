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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.stream.IntStream;

/**
 * Generates methods that pass their parameters to another method with different types: bridge methods, adapters
 * between functional interfaces and references to functions.
 */
public final class ForwardingUtils {
    private ForwardingUtils() {
    }

    /**
     * Call another method with the parameters of the current method and return its result. Additional parameters are
     * ignored, and an undefined one selects the default value of the other method. The receiver is on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param methodInfo  the current method
     * @param target      the method to call
     * @param invocation  generates the call of a method, which can be an overload of the target
     * @throws Swc4jByteCodeCompilerException if a parameter or the result cannot be converted
     */
    public static void generateCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MethodInfo methodInfo,
            MethodInfo target,
            Invocation invocation) throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = new ArrayList<>(ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()));
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int[] slots = paramTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        if (methodInfo.isVarArgs()) {
            int fixed = targetTypes.size() - (target.isVarArgs() ? 1 : 0);
            if (fixed >= slots.length && (!target.isStatic() || !target.signature().nullableDefaults().isEmpty())) {
                if (target.isStatic()) {
                    code.aload(0);
                } else {
                    code.dup();
                }
                generateRestOmissions(code, classWriter, slots, fixed);
            }
            if (target.isVarArgs()) {
                slots = forwardRest(compiler, code, classWriter, ast, localVariableTable, paramTypes, slots,
                        fixed, targetTypes.get(fixed));
            } else if (fixed >= slots.length) {
                slots = unpackRest(code, classWriter, localVariableTable, paramTypes, slots, fixed);
            }
        }
        int fixedCount = getFixedCount(compiler, paramTypes, target);
        if (fixedCount > paramTypes.size() && !target.isStatic()) {
            // A shorter overload can omit trailing defaulted parameters of a function field.
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, paramTypes.size());
            CodeGeneratorUtils.loadInt(code, classWriter, fixedCount);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils",
                    "omitTrailingArguments", "(Ljava/lang/Object;II)V"));
            slots = Arrays.copyOf(slots, fixedCount);
            while (paramTypes.size() < fixedCount) {
                int index = paramTypes.size();
                paramTypes.add(targetTypes.get(index));
                slots[index] = localVariableTable.allocateTemporary(targetTypes.get(index));
                code.aconst_null();
                code.astore(slots[index]);
            }
        }
        // The instance of a function knows if the caller omits an argument whose parameter can also be null
        boolean isOmissionPossible = target.isStatic() && !target.signature().nullableDefaults().isEmpty();
        int omissionSlot = !isOmissionPossible ? -1 : localVariableTable.allocateTemporary("Ljava/util/BitSet;");
        if (isOmissionPossible) {
            generateOmittedArguments(code, classWriter);
            code.astore(omissionSlot);
        }
        boolean isMasked = target.hasMaskedOverload() && IntStream.range(0, fixedCount).anyMatch(
                i -> i >= paramTypes.size() || isUndefinedPossible(paramTypes.get(i), target, i)
                        || isOmissionPossible && isNullableDefault(paramTypes.get(i), target, i));
        int[] maskSlots = new int[isMasked ? DefaultMaskUtils.getMaskCount(targetTypes.size()) : 0];
        for (int i = 0; i < maskSlots.length; i++) {
            maskSlots[i] = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
            code.iconst(0);
            code.istore(maskSlots[i]);
        }
        for (int i = 0; i < fixedCount; i++) {
            List<Integer> endBranches = List.of();
            if (i >= paramTypes.size()) {
                CodeGeneratorUtils.loadDefaultValue(code, targetTypes.get(i));
                if (target.signature().defaultParameters().contains(i)) {
                    CallUtils.generateMaskBit(code, classWriter, maskSlots, i);
                }
                continue;
            }
            boolean isNullable = isOmissionPossible && isNullableDefault(paramTypes.get(i), target, i);
            if (isNullable || isUndefinedPossible(paramTypes.get(i), target, i)) {
                code.aload(slots[i]);
                List<Integer> presentBranches = new ArrayList<>(List.of(code.getCurrentOffset()));
                code.ifnonnull(0);
                if (isNullable) {
                    ForwardingUtils.generateOmissionCheck(code, classWriter, omissionSlot, i);
                    presentBranches.add(code.getCurrentOffset());
                    code.ifeq(0);
                }
                if (isMasked) {
                    CallUtils.generateMaskBit(code, classWriter, maskSlots, i);
                    CodeGeneratorUtils.loadDefaultValue(code, targetTypes.get(i));
                    endBranches = CodeGeneratorUtils.generateGoto(code);
                } else {
                    // Only the last parameter has a default value, which the overload without it calculates
                    invocation.generate(CallUtils.getOverloadWithoutLastParameter(target));
                    generateReturn(compiler, code, classWriter, ast, target.returnType(), methodInfo.returnType());
                }
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
            ValueConversionUtils.convert(compiler, code, classWriter, ast, paramTypes.get(i), targetTypes.get(i));
            CodeGeneratorUtils.patchBranches(code, endBranches);
        }
        if (fixedCount < targetTypes.size()) {
            String elementType = TypeConversionUtils.getArrayElementType(targetTypes.get(fixedCount));
            CodeGeneratorUtils.loadInt(code, classWriter, paramTypes.size() - fixedCount);
            CodeGeneratorUtils.newArray(code, classWriter, elementType);
            for (int i = fixedCount; i < paramTypes.size(); i++) {
                code.dup();
                CodeGeneratorUtils.loadInt(code, classWriter, i - fixedCount);
                CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
                ValueConversionUtils.convert(compiler, code, classWriter, ast, paramTypes.get(i), elementType);
                CodeGeneratorUtils.storeArrayElement(code, elementType);
            }
        }
        invocation.generate(isMasked ? CallUtils.generateDefaultMasks(
                code, classWriter, target, new int[maskSlots.length], maskSlots) : target);
        generateReturn(compiler, code, classWriter, ast, target.returnType(), methodInfo.returnType());
    }

    /** The function is on the stack. Mark the fixed parameters missing from a packed tail. */
    public static void generateRestOmissions(CodeBuilder code, ClassWriter writer, int[] slots, int fixed) {
        int start = slots.length - 1;
        code.aload(slots[start]);
        CodeGeneratorUtils.loadInt(code, writer, start);
        CodeGeneratorUtils.loadInt(code, writer, fixed);
        code.invokestatic(writer.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils", "omitMissingArguments",
                "(Ljava/lang/Object;Ljava/lang/Object;II)V"));
    }

    /** Move the boundary between fixed and rest arguments without nesting the incoming array. */
    public static int[] forwardRest(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter writer, ISwc4jAst ast,
                                    LocalVariableTable locals, List<String> types, int[] slots, int fixed, String array)
            throws Swc4jByteCodeCompilerException {
        int start = slots.length - 1;
        if (start < fixed) {
            slots = unpackRest(code, writer, locals, types, slots, fixed + 1, true);
            start = fixed;
        }
        if (start == fixed && types.get(start).equals(array)) {
            return slots;
        }
        if (start > fixed) {
            CodeGeneratorUtils.loadInt(code, writer, slots.length - fixed);
            CodeGeneratorUtils.newArray(code, writer, ConstantJavaType.LJAVA_LANG_OBJECT);
            for (int i = fixed; i < slots.length; i++) {
                code.dup();
                CodeGeneratorUtils.loadInt(code, writer, i - fixed);
                CodeGeneratorUtils.loadParameter(code, slots[i], types.get(i));
                ValueConversionUtils.convert(compiler, code, writer, ast, types.get(i), ConstantJavaType.LJAVA_LANG_OBJECT);
                code.aastore();
            }
            code.invokestatic(writer.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils", "expandRest",
                    "([Ljava/lang/Object;)[Ljava/lang/Object;"));
        } else {
            code.aload(slots[start]);
        }
        ValueConversionUtils.convert(compiler, code, writer, ast, ConstantJavaType.LJAVA_LANG_OBJECT, array);
        types.subList(fixed, types.size()).clear();
        types.add(array);
        slots = Arrays.copyOf(slots, fixed + 1);
        slots[fixed] = locals.allocateTemporary(array);
        code.astore(slots[fixed]);
        return slots;
    }

    /**
     * Read individual arguments of a fixed-arity implementation from a rest array.
     *
     * @param code the method body
     * @param classWriter the generated class
     * @param locals the local variables
     * @param types the slot types, updated with the unpacked arguments
     * @param slots the parameter slots
     * @param count the number of parameters in the implementation
     * @return the slots with the individual arguments
     */
    public static int[] unpackRest(CodeBuilder code, ClassWriter classWriter, LocalVariableTable locals,
                                   List<String> types, int[] slots, int count) {
        return unpackRest(code, classWriter, locals, types, slots, count, false);
    }

    /**
     * Read fixed parameters followed by an optional rest parameter from a rest array.
     *
     * @param code the method body
     * @param classWriter the generated class
     * @param locals the local variables
     * @param types the slot types, updated with the unpacked arguments
     * @param slots the parameter slots
     * @param count the number of parameters in the implementation
     * @param keepRest whether the last parameter takes the remaining array
     * @return the slots with the individual arguments
     */
    public static int[] unpackRest(CodeBuilder code, ClassWriter classWriter, LocalVariableTable locals,
                                   List<String> types, int[] slots, int count, boolean keepRest) {
        int start = slots.length - 1;
        int[] expanded = java.util.Arrays.copyOf(slots, count);
        String arrayType = types.remove(start);
        for (int i = start; i < count; i++) {
            boolean tail = keepRest && i == count - 1;
            types.add(tail ? arrayType : ConstantJavaType.LJAVA_LANG_OBJECT);
            expanded[i] = locals.allocateTemporary(types.get(i));
            code.aload(slots[start]);
            CodeGeneratorUtils.loadInt(code, classWriter, i - start);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils",
                    tail ? "getRemainingArguments" : "getArgument", "(Ljava/lang/Object;I)Ljava/lang/Object;"));
            if (tail) {
                code.checkcast(classWriter.getConstantPool().addClass(arrayType));
            }
            code.astore(expanded[i]);
        }
        return expanded;
    }

    /** Test one omission bit, including parameters beyond the first word. */
    public static void generateOmissionCheck(CodeBuilder code, ClassWriter classWriter, int slot, int index) {
        code.aload(slot);
        CodeGeneratorUtils.loadInt(code, classWriter, index);
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils", "isOmitted", "(Ljava/util/BitSet;I)Z"));
    }

    /**
     * Push the bits of the arguments that the caller of the current function omits.
     *
     * @param code        the code
     * @param classWriter the class writer
     */
    public static void generateOmittedArguments(CodeBuilder code, ClassWriter classWriter) {
        code.aload(0);
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils", "takeOmittedArguments",
                "(Ljava/lang/Object;)Ljava/util/BitSet;"));
    }

    /**
     * Return the result of another method.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param resultType  the return type of the method that was called
     * @param returnType  the return type of the current method
     * @throws Swc4jByteCodeCompilerException if the result cannot be converted
     */
    public static void generateReturn(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String resultType,
            String returnType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
            code.discardTo(0);
        } else if (ConstantJavaType.ABBR_VOID.equals(resultType)) {
            // A function without a result returns undefined
            code.aconst_null();
        } else {
            ValueConversionUtils.convert(compiler, code, classWriter, ast, resultType, returnType);
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
    }

    /**
     * Get the number of arguments that are not packed into the array of a rest parameter.
     */
    private static int getFixedCount(ByteCodeCompiler compiler, List<String> paramTypes, MethodInfo target) {
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        int lastIndex = targetTypes.size() - 1;
        boolean isArrayPassed = !target.isVarArgs() || paramTypes.size() == targetTypes.size()
                && TypeConversionUtils.isArrayDescriptor(paramTypes.get(lastIndex))
                && ClassHierarchyUtils.isAssignable(compiler, paramTypes.get(lastIndex), targetTypes.get(lastIndex));
        return isArrayPassed ? targetTypes.size() : lastIndex;
    }

    /**
     * Check if a method can pass its parameters to another method and return its result.
     *
     * @param compiler   the compiler
     * @param paramTypes the parameter types of the method
     * @param returnType the return type of the method
     * @param target     the other method
     * @return true if all types can be converted
     */
    public static boolean isForwardable(
            ByteCodeCompiler compiler, List<String> paramTypes, String returnType, MethodInfo target) {
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        int fixedCount = getFixedCount(compiler, paramTypes, target);
        if (paramTypes.size() < fixedCount || target.isDefaultOverload() && paramTypes.size() > targetTypes.size()) {
            return false;
        }
        int count = fixedCount < targetTypes.size() ? paramTypes.size() : fixedCount;
        for (int i = 0; i < count; i++) {
            String targetType = i < fixedCount ? targetTypes.get(i)
                    : TypeConversionUtils.getArrayElementType(targetTypes.get(fixedCount));
            if (!compiler.getMemberResolver().isConvertible(paramTypes.get(i), targetType)
                    && !compiler.getInterfaceAdapterResolver().isStructurallyConvertible(paramTypes.get(i), targetType)) {
                return false;
            }
        }
        if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
            return true;
        }
        return ConstantJavaType.ABBR_VOID.equals(target.returnType())
                ? !TypeConversionUtils.isPrimitiveType(returnType)
                : compiler.getMemberResolver().isConvertible(target.returnType(), returnType)
                || compiler.getInterfaceAdapterResolver().isStructurallyConvertible(target.returnType(), returnType);
    }

    /**
     * Has a parameter a default value that does not replace null, so only an omitted argument selects it.
     */
    private static boolean isNullableDefault(String paramType, MethodInfo target, int index) {
        return target.signature().defaultParameters().contains(index)
                && !TypeConversionUtils.isPrimitiveType(paramType) && !isUndefinedPossible(paramType, target, index);
    }

    /**
     * Can a parameter be undefined although the method to call has a default value for this case.
     */
    private static boolean isUndefinedPossible(String paramType, MethodInfo target, int index) {
        MethodInfo.Signature signature = target.signature();
        return signature.defaultParameters().contains(index) && !TypeConversionUtils.isPrimitiveType(paramType)
                && (!signature.nullableDefaults().contains(index) || TypeConversionUtils.isPrimitiveType(
                ScoreUtils.parseParameterDescriptors(target.descriptor()).get(index)));
    }

    /**
     * Generates the call of a method, whose receiver and arguments are on the stack.
     */
    @FunctionalInterface
    public interface Invocation {
        /**
         * Generate the call.
         *
         * @param methodInfo the method
         * @throws Swc4jByteCodeCompilerException if the call cannot be generated
         */
        void generate(MethodInfo methodInfo) throws Swc4jByteCodeCompilerException;
    }
}
