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

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/**
 * Generates the calls of methods, functions and constructors.
 */
public final class CallUtils {
    private CallUtils() {
    }

    /**
     * Add the arguments that a call omits, which are undefined.
     *
     * @param args       the arguments
     * @param methodInfo the method with all parameters
     * @param paramCount the count of its parameters
     * @return the arguments
     */
    public static List<Argument> addOmittedArguments(List<Argument> args, MethodInfo methodInfo, int paramCount) {
        List<Argument> allArgs = new ArrayList<>(args);
        while (allArgs.size() < (methodInfo.isVarArgs() ? paramCount - 1 : paramCount)) {
            allArgs.add(new Argument(Swc4jAstIdent.create("undefined"), Argument.TYPE_UNDEFINED));
        }
        return allArgs;
    }

    /**
     * Find the constructor that matches the arguments.
     *
     * @param compiler    the compiler
     * @param ast         the expression that calls the constructor
     * @param owner       the internal name of the class
     * @param args        the arguments
     * @param isDelegated true if a constructor calls it by super() or this()
     * @return the constructor
     * @throws Swc4jByteCodeCompilerException if no constructor matches or if it is not accessible
     */
    public static MemberResolver.ResolvedMethod findConstructor(
            ByteCodeCompiler compiler, ISwc4jAst ast, String owner, List<Argument> args, boolean isDelegated)
            throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod constructor =
                compiler.getMemberResolver().findConstructor(ast, owner, args, isDelegated);
        if (constructor == null) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Constructor not found: " + getClassName(owner) + " with argument types " + args);
        }
        return constructor;
    }

    /**
     * Find the function that matches the arguments. The functions of the innermost namespace win.
     *
     * @param compiler the compiler
     * @param ast      the expression that calls the function
     * @param name     the name of the function
     * @param args     the arguments
     * @return the function or null if no function matches
     * @throws Swc4jByteCodeCompilerException if the call is ambiguous
     */
    public static MemberResolver.ResolvedMethod findFunction(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        String owner = getFunctionOwner(compiler, name);
        return owner == null ? null : compiler.getMemberResolver().findMethod(ast, owner, name, args, null);
    }

    /**
     * Generate an argument.
     *
     * @param compiler     the compiler
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param expr         the argument
     * @param paramType    the type of the parameter in the class file
     * @param declaredType the type of the parameter after the type parameters are replaced
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateArgument(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType declaredType) throws Swc4jByteCodeCompilerException {
        if (declaredType.type().equals(paramType.type())) {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, expr, paramType.type(), declaredType.genericTypeInfo());
        } else {
            // The class file has an object where the source code has the type argument
            compiler.getExpressionProcessor().generateElement(code, classWriter, expr, declaredType);
        }
    }

    /**
     * Generate the arguments of a call. An undefined argument selects the default value of its parameter.
     *
     * @param compiler      the compiler
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param passedArgs    the arguments
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @param isSuperCall   true if the call must not run an override
     * @return the method to call, which has additional parameters if the default value of an inner parameter is used
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static MemberResolver.ResolvedMethod generateArguments(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Argument> passedArgs,
            MemberResolver.ResolvedMethod method,
            Map<Object, GenericTypeInfo.ElementType> typeArguments,
            boolean isSuperCall) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<Argument> args = addOmittedArguments(passedArgs, methodInfo, paramTypes.size());
        int fixedCount = paramTypes.size();
        if (methodInfo.isVarArgs()) {
            String arrayType = paramTypes.get(paramTypes.size() - 1);
            Argument lastArg = args.size() == paramTypes.size() ? args.get(args.size() - 1) : null;
            // An argument that fits the array type stands for the whole array
            boolean isArrayPassed = lastArg != null && (lastArg.isNull()
                    || ClassHierarchyUtils.isAssignable(compiler, lastArg.type(), arrayType)
                    || !compiler.getMemberResolver().isConvertible(
                    lastArg.type(), TypeConversionUtils.getArrayElementType(arrayType))
                    && LiteralUtils.isConvertible(compiler, lastArg.expr(), arrayType));
            if (!isArrayPassed) {
                fixedCount--;
            }
        }
        int defaultMask = 0;
        for (int i = 0; i < fixedCount; i++) {
            GenericTypeInfo.ElementType paramType =
                    new GenericTypeInfo.ElementType(paramTypes.get(i), methodInfo.signature().getParameterTypeInfo(i));
            if (Argument.TYPE_UNDEFINED.equals(args.get(i).type())
                    && methodInfo.signature().defaultParameters().contains(i)) {
                defaultMask |= 1 << i;
                CodeGeneratorUtils.loadDefaultValue(code, paramType.type());
            } else {
                generateArgument(compiler, code, classWriter, args.get(i).expr(), paramType,
                        paramType.substitute(typeArguments));
            }
        }
        if (fixedCount < paramTypes.size()) {
            GenericTypeInfo arrayTypeInfo = methodInfo.signature().getParameterTypeInfo(fixedCount);
            GenericTypeInfo.ElementType elementType = arrayTypeInfo == null ? null : arrayTypeInfo.getElementType();
            GenericTypeInfo.ElementType componentType = new GenericTypeInfo.ElementType(
                    TypeConversionUtils.getArrayElementType(paramTypes.get(fixedCount)),
                    elementType == null ? null : elementType.genericTypeInfo());
            generateVarArgs(compiler, code, classWriter, args.subList(fixedCount, args.size()), componentType,
                    componentType.substitute(typeArguments));
        }
        return defaultMask == 0 ? method : new MemberResolver.ResolvedMethod(method.owner(),
                generateDefaultMask(code, classWriter, methodInfo, isSuperCall
                        ? defaultMask | MethodGenerationUtils.MASK_SUPER : defaultMask), method.isInterface());
    }

    /**
     * Generate the arguments of a call and the call. A call that never returns ends the reachable code.
     *
     * @param compiler      the compiler
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param ast           the call
     * @param args          the arguments
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            List<Argument> args,
            MemberResolver.ResolvedMethod method,
            Map<Object, GenericTypeInfo.ElementType> typeArguments) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod invokedMethod =
                generateArguments(compiler, code, classWriter, args, method, typeArguments, false);
        if (ConstantJavaMethod.METHOD_INIT.equals(method.methodInfo().methodName())) {
            invokedMethod = generateCapturedArguments(compiler, code, classWriter, invokedMethod);
        }
        generateInvocation(compiler, code, classWriter, ast, invokedMethod);
        GenericTypeInfo.ElementType returnType = method.methodInfo().getReturnElementType();
        GenericTypeInfo.ElementType declaredType = returnType.substitute(typeArguments);
        if (!declaredType.type().equals(returnType.type()) && !ConstantJavaType.ABBR_VOID.equals(declaredType.type())) {
            ValueConversionUtils.convertElement(
                    compiler, code, classWriter, ast, returnType.type(), declaredType.getBoxedType());
        }
    }

    /**
     * Pass the variables that a class expression uses to its constructor.
     */
    private static MemberResolver.ResolvedMethod generateCapturedArguments(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, MemberResolver.ResolvedMethod method) {
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
        if (typeInfo == null || typeInfo.getCapturedVariables().isEmpty()) {
            return method;
        }
        StringBuilder types = new StringBuilder();
        for (CapturedVariable capturedVariable : typeInfo.getCapturedVariables()) {
            VariableUtils.resolveCapture(compiler, code, classWriter, capturedVariable.name());
            types.append(capturedVariable.type());
        }
        MethodInfo methodInfo = method.methodInfo();
        return new MemberResolver.ResolvedMethod(method.owner(), new MethodInfo(methodInfo.methodName(),
                methodInfo.descriptor().replace(")", types + ")"), methodInfo.returnType(), false, false, false,
                methodInfo.access()), false);
    }

    private static MethodInfo generateDefaultMask(
            CodeBuilder code, ClassWriter classWriter, MethodInfo methodInfo, int defaultMask) {
        CodeGeneratorUtils.loadInt(code, classWriter, defaultMask);
        boolean isConstructor = ConstantJavaMethod.METHOD_INIT.equals(methodInfo.methodName());
        if (isConstructor) {
            code.aconst_null();
        }
        int end = methodInfo.descriptor().indexOf(')');
        return new MethodInfo(MethodGenerationUtils.getMaskedName(methodInfo.methodName()),
                methodInfo.descriptor().substring(0, end) + MethodGenerationUtils.getMaskedParameters(isConstructor)
                        + methodInfo.descriptor().substring(end),
                methodInfo.returnType(), methodInfo.isStatic(), false, false, methodInfo.access());
    }

    /**
     * Generate a call of an interface method. The receiver and the arguments are on the stack.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param owner       the internal name of the interface
     * @param name        the method name
     * @param descriptor  the method descriptor
     */
    public static void generateInterfaceCall(
            CodeBuilder code, ClassWriter classWriter, String owner, String name, String descriptor) {
        int slotCount = 1;
        for (String paramType : ScoreUtils.parseParameterDescriptors(descriptor)) {
            slotCount += CodeGeneratorUtils.getSlotSize(paramType);
        }
        code.invokeinterface(classWriter.getConstantPool().addInterfaceMethodRef(owner, name, descriptor), slotCount);
    }

    /**
     * Generate the invocation of a method. The receiver and the arguments are on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if the access to the method cannot be generated
     */
    public static void generateInvocation(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        var cp = classWriter.getConstantPool();
        String owner = method.owner();
        String name = methodInfo.methodName();
        String descriptor = methodInfo.descriptor();
        // The arguments can be on other lines than the call
        LineNumberUtils.setLineNumber(compiler, code, ast);
        if (MemberAccessorUtils.isAccessorNeeded(compiler, classWriter, methodInfo.access(), owner)) {
            MemberAccessorUtils.generateProtectedCall(compiler, code, classWriter, ast, method);
        } else if (methodInfo.isStatic()) {
            code.invokestatic(method.isInterface()
                    ? cp.addInterfaceMethodRef(owner, name, descriptor)
                    : cp.addMethodRef(owner, name, descriptor));
        } else if (ConstantJavaMethod.METHOD_INIT.equals(name)) {
            code.invokespecial(cp.addMethodRef(owner, name, descriptor));
        } else if (method.isInterface()) {
            generateInterfaceCall(code, classWriter, owner, name, descriptor);
        } else {
            code.invokevirtual(cp.addMethodRef(owner, name, descriptor));
        }
    }

    private static void generateVarArgs(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Argument> args,
            GenericTypeInfo.ElementType componentType,
            GenericTypeInfo.ElementType declaredType) throws Swc4jByteCodeCompilerException {
        CodeGeneratorUtils.loadInt(code, classWriter, args.size());
        CodeGeneratorUtils.newArray(code, classWriter, componentType.type());
        for (int i = 0; i < args.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            generateArgument(compiler, code, classWriter, args.get(i).expr(), componentType, declaredType);
            CodeGeneratorUtils.storeArrayElement(code, componentType.type());
        }
    }

    /**
     * Get the name of a class for messages. The program only knows the JavaScript name of an error class.
     */
    private static String getClassName(String internalName) {
        String errorPackage = "com/caoccao/swc4j/exceptions/Js";
        return internalName.startsWith(errorPackage)
                ? internalName.substring(errorPackage.length()) : internalName.replace('/', '.');
    }

    /**
     * Get the class that has the functions of the innermost namespace that declares the name.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return the internal name of the class or null if there is no such function
     */
    public static String getFunctionOwner(ByteCodeCompiler compiler, String name) {
        var registry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        String packageName = compiler.getMemory().getScopedPackage().getCurrentPackage();
        while (true) {
            boolean isDeclared = registry.getFunctions(packageName).stream()
                    .anyMatch(fnDecl -> name.equals(fnDecl.getIdent().getSym()));
            if (isDeclared) {
                String className = registry.getDummyClassName(packageName);
                return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Get an exception for a call without a matching method.
     *
     * @param compiler the compiler
     * @param ast      the call
     * @param name     the name of the method
     * @param args     the arguments
     * @return the exception
     */
    public static Swc4jByteCodeCompilerException getNotFoundException(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args) {
        return new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                "Method not found: " + name + " with argument types " + args);
    }

    /**
     * Get the type of the result of a call.
     *
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @return the type
     */
    public static GenericTypeInfo.ElementType getReturnType(
            MemberResolver.ResolvedMethod method, Map<Object, GenericTypeInfo.ElementType> typeArguments) {
        GenericTypeInfo.ElementType returnType = method.methodInfo().getReturnElementType();
        GenericTypeInfo.ElementType declaredType = returnType.substitute(typeArguments);
        return declaredType.type().equals(returnType.type()) || ConstantJavaType.ABBR_VOID.equals(declaredType.type())
                ? new GenericTypeInfo.ElementType(returnType.type(), declaredType.genericTypeInfo())
                : new GenericTypeInfo.ElementType(declaredType.getBoxedType(), declaredType.genericTypeInfo());
    }

    /**
     * Get the types that replace the type parameters of a method and its class in a call.
     *
     * @param compiler     the compiler
     * @param receiverType the type of the receiver or null
     * @param method       the method
     * @param typeArgs     the type arguments of the call
     * @param args         the arguments, whose types are used if the call has no type arguments
     * @return the types by type parameter
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            ByteCodeCompiler compiler,
            GenericTypeInfo.ElementType receiverType,
            MemberResolver.ResolvedMethod method,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            List<Argument> args) throws Swc4jByteCodeCompilerException {
        Map<Object, GenericTypeInfo.ElementType> typeArguments = new HashMap<>(receiverType == null
                ? Map.of() : compiler.getMemberResolver().getTypeArguments(receiverType, method.owner()));
        List<Swc4jAstTsTypeParam> typeParams = method.methodInfo().signature().typeParams();
        if (typeArgs.isPresent()) {
            List<ISwc4jAstTsType> types = typeArgs.get().getParams();
            for (int i = 0; i < Math.min(typeParams.size(), types.size()); i++) {
                GenericTypeInfo.ElementType type = compiler.getTypeResolver().toElementType(types.get(i));
                typeArguments.put(typeParams.get(i), ConstantJavaType.ABBR_VOID.equals(type.type())
                        ? GenericTypeInfo.ElementType.OBJECT : type);
            }
        } else if (!typeParams.isEmpty()) {
            typeArguments.putAll(inferTypeArguments(compiler, typeParams, method.methodInfo(), args, typeArguments));
        }
        return typeArguments;
    }

    /**
     * Check if there is a function with a name in the current namespace or in one of the outer namespaces.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return true if the function is declared
     */
    public static boolean hasFunction(ByteCodeCompiler compiler, String name) {
        return getFunctionOwner(compiler, name) != null;
    }

    /**
     * Get an argument with the type that decides the overload selection. The type of a function literal is not final
     * before the method is known, so only the fact that it is a function is known.
     *
     * @param compiler the compiler
     * @param argExpr  the argument
     * @return the argument
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public static Argument inferArgument(ByteCodeCompiler compiler, ISwc4jAstExpr argExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(argExpr);
        if (expr instanceof Swc4jAstArrowExpr || expr instanceof Swc4jAstFnExpr
                || compiler.getFunctionTypeResolver().findReference(expr) != null) {
            return new Argument(expr, Argument.TYPE_FUNCTION);
        }
        if (compiler.getTypeResolver().isUndefined(expr)) {
            return new Argument(expr, Argument.TYPE_UNDEFINED);
        }
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return new Argument(expr, type == null ? CodeBuilder.TYPE_NULL : type);
    }

    /**
     * Get the arguments of a call with their types.
     *
     * @param compiler    the compiler
     * @param args        the arguments
     * @param description the kind of the call for messages, e.g. "method calls"
     * @return the arguments
     * @throws Swc4jByteCodeCompilerException if an argument is spread
     */
    public static List<Argument> inferArguments(
            ByteCodeCompiler compiler, List<Swc4jAstExprOrSpread> args, String description)
            throws Swc4jByteCodeCompilerException {
        List<Argument> arguments = new ArrayList<>();
        for (Swc4jAstExprOrSpread arg : args) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), arg,
                        "Spread arguments not supported in " + description);
            }
            arguments.add(inferArgument(compiler, arg.getExpr()));
        }
        return arguments;
    }

    /**
     * Infer type arguments from the arguments of a call. The type of an integer is not used, because the type parameter
     * can stand for a number with a fraction.
     *
     * @param compiler      the compiler
     * @param typeParams    the type parameters
     * @param methodInfo    the method
     * @param args          the arguments
     * @param typeArguments the types of the other type parameters
     * @return the types by type parameter, which does not contain the ones that are not known
     */
    public static Map<Object, GenericTypeInfo.ElementType> inferTypeArguments(
            ByteCodeCompiler compiler,
            List<Swc4jAstTsTypeParam> typeParams,
            MethodInfo methodInfo,
            List<Argument> args,
            Map<Object, GenericTypeInfo.ElementType> typeArguments) {
        Map<Object, GenericTypeInfo.ElementType> result = new HashMap<>();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        // The types of the parameters of a function come from the other arguments
        for (boolean isFunction : new boolean[]{false, true}) {
            for (int i = 0; i < args.size(); i++) {
                Argument arg = args.get(i);
                int index = Math.min(i, paramTypes.size() - 1);
                GenericTypeInfo paramTypeInfo = index < 0 ? null : methodInfo.signature().getParameterTypeInfo(index);
                if (paramTypeInfo == null || arg.expr() == null || arg.isNull()
                        || Argument.TYPE_FUNCTION.equals(arg.type()) != isFunction) {
                    continue;
                }
                GenericTypeInfo.ElementType paramType =
                        new GenericTypeInfo.ElementType(paramTypes.get(index), paramTypeInfo);
                if (methodInfo.isVarArgs() && index == paramTypes.size() - 1
                        && !TypeConversionUtils.isArrayDescriptor(arg.type()) && paramTypeInfo.getElementType() != null) {
                    paramType = paramTypeInfo.getElementType();
                }
                try {
                    if (isFunction) {
                        Map<Object, GenericTypeInfo.ElementType> knownTypes = new HashMap<>(typeArguments);
                        knownTypes.putAll(result);
                        GenericTypeInfo.ElementType returnType = compiler.getArrowExpressionProcessor()
                                .inferReturnType(arg.expr(), paramType.substitute(knownTypes));
                        if (returnType != null && paramTypeInfo.getReturnType() != null) {
                            unify(compiler, typeParams, paramTypeInfo.getReturnType(), returnType, result, true);
                        }
                    } else {
                        unify(compiler, typeParams, paramType,
                                compiler.getTypeResolver().inferElementType(arg.expr()), result, true);
                    }
                } catch (Swc4jByteCodeCompilerException | PendingTypeException e) {
                    // The error is reported when the argument is generated
                }
            }
        }
        return result;
    }

    private static void unify(
            ByteCodeCompiler compiler,
            List<Swc4jAstTsTypeParam> typeParams,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType type,
            Map<Object, GenericTypeInfo.ElementType> result,
            boolean isValue) {
        GenericTypeInfo paramTypeInfo = paramType.genericTypeInfo();
        if (paramTypeInfo == null || type.type() == null || ConstantJavaType.ABBR_VOID.equals(type.type())) {
            return;
        }
        Object variable = paramTypeInfo.getVariable();
        if (variable != null) {
            String primitiveType = TypeConversionUtils.getPrimitiveType(type.type());
            boolean isInteger = TypeConversionUtils.isNumericPrimitive(primitiveType)
                    && !ArithmeticUtils.isFloatingPoint(primitiveType);
            if (typeParams.stream().anyMatch(typeParam -> typeParam == variable) && !(isValue && isInteger)
                    && !ArithmeticUtils.isErased(compiler, type.type())) {
                result.merge(variable, new GenericTypeInfo.ElementType(type.getBoxedType(), type.withoutLiterals()),
                        (type1, type2) -> compiler.getTypeResolver().getCommonType(type1, type2));
            }
            return;
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (typeInfo == null) {
            if (paramTypeInfo.isArray() && TypeConversionUtils.isArrayDescriptor(type.type())) {
                unify(compiler, typeParams, paramTypeInfo.getElementType(), new GenericTypeInfo.ElementType(
                        TypeConversionUtils.getArrayElementType(type.type()), null), result, false);
            }
            return;
        }
        boolean isContainer = paramTypeInfo.isArray() && typeInfo.isArray() || paramTypeInfo.isRecord() && typeInfo.isRecord();
        if (isContainer && paramTypeInfo.getElementType() != null && typeInfo.getElementType() != null) {
            unify(compiler, typeParams, paramTypeInfo.getElementType(), typeInfo.getElementType(), result, false);
        } else if (paramTypeInfo.getKind() == GenericTypeInfo.Kind.CLASS && typeInfo.getKind() == GenericTypeInfo.Kind.CLASS) {
            for (int i = 0; i < Math.min(
                    paramTypeInfo.getElementTypes().size(), typeInfo.getElementTypes().size()); i++) {
                unify(compiler, typeParams, paramTypeInfo.getElementTypes().get(i),
                        typeInfo.getElementTypes().get(i), result, false);
            }
        } else if (paramTypeInfo.getReturnType() != null && typeInfo.getReturnType() != null) {
            unify(compiler, typeParams, paramTypeInfo.getReturnType(), typeInfo.getReturnType(), result, true);
        }
    }
}
